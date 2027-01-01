//! Running a parser so that a panic, a hang, or a flood becomes an error.
//!
//! This needs panics to unwind, which is the default. With `panic = "abort"` in a profile, a
//! broken file would end the whole program.

use super::CvError;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// Readers that may have run over time and not ended yet, before new files are refused.
const MAX_STUCK: usize = 3;
/// Time for a reader that noticed its deadline to say so.
const GRACE: Duration = Duration::from_secs(1);
/// Room for the nesting the PDF reader itself allows.
const STACK_BYTES: usize = 32 * 1024 * 1024;

static STUCK: AtomicUsize = AtomicUsize::new(0);

/// Why a parser was stopped from inside.
struct Stopped(CvError);

/// When to stop.
#[derive(Debug, Clone, Copy)]
pub(super) struct Deadline(Instant);

impl Deadline {
    #[cfg(test)]
    pub(super) fn after(time: Duration) -> Self {
        Self(Instant::now() + time)
    }

    pub(super) fn check(self) -> Result<(), CvError> {
        if Instant::now() < self.0 {
            Ok(())
        } else {
            Err(CvError::TimedOut)
        }
    }

    /// Leaves a callback that has no way to return an error. [`run`] catches it, and no
    /// panic message is printed.
    pub(super) fn stop(error: CvError) -> ! {
        resume_unwind(Box::new(Stopped(error)))
    }
}

/// What a file may still unpack to, over all of its streams and parts together.
#[derive(Debug)]
pub(super) struct Budget(usize);

impl Budget {
    pub(super) fn new(bytes: usize) -> Self {
        Self(bytes)
    }

    pub(super) fn left(&self) -> usize {
        self.0
    }

    pub(super) fn spend(&mut self, bytes: usize) -> Result<(), CvError> {
        self.0 = self.0.checked_sub(bytes).ok_or(CvError::TooLarge)?;
        Ok(())
    }
}

/// Runs `parse` on its own thread. A thread cannot be killed, so one that ignores its
/// deadline is left behind until it ends, and counted; [`MAX_STUCK`] bounds how many there
/// can be.
pub(super) fn run<T, F>(limit: Duration, parse: F) -> Result<T, CvError>
where
    T: Send + 'static,
    F: FnOnce(&Deadline) -> Result<T, CvError> + Send + 'static,
{
    if STUCK.load(Ordering::SeqCst) >= MAX_STUCK {
        return Err(CvError::Busy);
    }
    let deadline = Deadline(Instant::now() + limit);
    let (sender, receiver) = mpsc::sync_channel(1);
    // Set by whichever side leaves first: the reader when it ends, or the caller when it gives up.
    let left = Arc::new(AtomicBool::new(false));
    let reader_left = Arc::clone(&left);
    thread::Builder::new()
        .name("cv-reader".to_owned())
        .stack_size(STACK_BYTES)
        .spawn(move || {
            let outcome = catch_unwind(AssertUnwindSafe(|| parse(&deadline)));
            let result = outcome.unwrap_or_else(|payload| {
                Err(payload
                    .downcast::<Stopped>()
                    .map_or(CvError::Damaged, |stopped| stopped.0))
            });
            // The receiver is gone when the caller already gave up.
            let _ = sender.send(result);
            if reader_left.swap(true, Ordering::SeqCst) {
                STUCK.fetch_sub(1, Ordering::SeqCst);
            }
        })
        .map_err(|_| CvError::Busy)?;
    receiver.recv_timeout(limit + GRACE).unwrap_or_else(|_| {
        STUCK.fetch_add(1, Ordering::SeqCst);
        if left.swap(true, Ordering::SeqCst) {
            STUCK.fetch_sub(1, Ordering::SeqCst);
        }
        Err(CvError::TimedOut)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_a_stop_and_a_hang_become_errors() {
        let soon = Duration::from_millis(50);
        assert_eq!(run(soon, |_| Ok(7)), Ok(7));
        assert_eq!(
            run::<(), _>(soon, |_| panic!("parser bug")),
            Err(CvError::Damaged)
        );
        assert_eq!(
            run::<(), _>(soon, |_| Deadline::stop(CvError::TooLarge)),
            Err(CvError::TooLarge)
        );
    }

    #[test]
    fn hung_readers_are_left_behind_up_to_a_limit() {
        let soon = Duration::from_millis(10);
        let (release, wait) = mpsc::channel::<()>();
        let wait = Arc::new(std::sync::Mutex::new(wait));
        for _ in 0..MAX_STUCK {
            let wait = Arc::clone(&wait);
            let hung = run(soon, move |_| {
                let _ = wait.lock().map(|wait| wait.recv());
                Ok(())
            });
            assert_eq!(hung, Err(CvError::TimedOut));
        }
        assert_eq!(run(soon, |_| Ok(())), Err(CvError::Busy));
        drop(release);
        while STUCK.load(Ordering::SeqCst) > 0 {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(run(soon, |_| Ok(())), Ok(()));
    }

    #[test]
    fn the_deadline_passes() {
        assert_eq!(Deadline(Instant::now()).check(), Err(CvError::TimedOut));
    }
}
