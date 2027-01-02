//! What the server and the command line share while they run.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use jobhelm_core::{Store, StoreError};

use crate::{
    Kind, Problem, boards::RefreshStatus, jobs::Places, secrets::Secrets, secrets::SecretsError,
    services::Services,
};

const WENT_WRONG: &str = "Something went wrong inside JobHelm. Please try again.";

/// A running JobHelm. Cloning it is cheap and shares everything.
#[derive(Clone)]
pub struct App(Arc<Inner>);

struct Inner {
    store: Mutex<Store>,
    /// Where the database is, and where copies of it go.
    folder: PathBuf,
    services: Arc<dyn Services>,
    secrets: Arc<dyn Secrets>,
    refresh: Mutex<RefreshStatus>,
    /// Held while accounts are read or changed, so that they take turns.
    mail: tokio::sync::Mutex<()>,
    places: Mutex<Places>,
    quitting: tokio::sync::watch::Sender<bool>,
    /// How many backups are being brought back, from the start of the upload.
    restoring: tokio::sync::watch::Sender<u32>,
    /// Held while the AI settings and their key are read or changed together.
    ai: tokio::sync::Mutex<()>,
}

impl App {
    /// Puts the parts together. `folder` is the data folder.
    pub fn new(
        store: Store,
        folder: PathBuf,
        services: Arc<dyn Services>,
        secrets: Arc<dyn Secrets>,
    ) -> Self {
        Self(Arc::new(Inner {
            store: Mutex::new(store),
            folder,
            services,
            secrets,
            refresh: Mutex::default(),
            mail: tokio::sync::Mutex::default(),
            places: Mutex::default(),
            quitting: tokio::sync::watch::Sender::new(false),
            restoring: tokio::sync::watch::Sender::new(0),
            ai: tokio::sync::Mutex::default(),
        }))
    }

    /// Works with the store on a thread that may block. Nothing else touches
    /// the store until `work` returns.
    pub async fn with_store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, StoreError> + Send + 'static,
    ) -> Result<T, Problem> {
        let inner = Arc::clone(&self.0);
        blocking(move || work(&mut lock(&inner.store)))
            .await?
            .map_err(Problem::from)
    }

    /// Works with the password store on a thread that may block: the system can
    /// ask the user for permission.
    pub(crate) async fn with_secrets<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Secrets) -> Result<T, SecretsError> + Send + 'static,
    ) -> Result<T, Problem> {
        let secrets = Arc::clone(&self.0.secrets);
        blocking(move || work(&*secrets))
            .await?
            .map_err(Problem::from)
    }

    /// Works with both on one thread that may block, so that stopping does not
    /// come between their changes. Lock the store only for its own steps: the
    /// system can ask the user for permission in between.
    pub(crate) async fn with_secrets_and_store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Secrets, &Mutex<Store>) -> Result<T, Problem> + Send + 'static,
    ) -> Result<T, Problem> {
        let inner = Arc::clone(&self.0);
        blocking(move || work(&*inner.secrets, &inner.store)).await?
    }

    pub(crate) fn services(&self) -> &Arc<dyn Services> {
        &self.0.services
    }

    pub(crate) fn refresh_state(&self) -> MutexGuard<'_, RefreshStatus> {
        lock(&self.0.refresh)
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.0.folder
    }

    pub(crate) fn places(&self) -> MutexGuard<'_, Places> {
        lock(&self.0.places)
    }

    /// Ends the program, unless it is in the middle of something and the user
    /// has not said to stop anyway.
    pub fn quit(&self, anyway: bool) -> Result<(), Problem> {
        let busy = if *self.0.restoring.borrow() > 0 {
            Some("JobHelm is going back to your backup. If you quit now, it finishes that first.")
        } else if self.refresh_state().running {
            Some(
                "JobHelm is still checking your job boards. Nothing is lost if you stop now: it \
                 checks again next time.",
            )
        } else if self.0.mail.try_lock().is_err() {
            Some(
                "JobHelm is still checking your email. Nothing is lost if you stop now: it checks \
                 again next time.",
            )
        } else {
            None
        };
        if let Some(busy) = busy.filter(|_| !anyway) {
            return Err(Problem::new(Kind::Conflict, busy));
        }
        self.0.quitting.send_replace(true);
        Ok(())
    }

    /// Returns once the user has quit.
    pub async fn until_quit(&self) {
        let mut quitting = self.0.quitting.subscribe();
        // The sender lives as long as this app, so waiting cannot fail.
        let _ = quitting.wait_for(|quitting| *quitting).await;
    }

    /// Notes that a backup is being brought back, for as long as the answer lives.
    pub(crate) fn start_restoring(&self) -> Restoring {
        self.0.restoring.send_modify(|running| *running += 1);
        Restoring(self.clone())
    }

    /// Returns once no backup is being brought back.
    pub async fn until_restored(&self) {
        let mut restoring = self.0.restoring.subscribe();
        // The sender lives as long as this app, so waiting cannot fail.
        let _ = restoring.wait_for(|running| *running == 0).await;
    }

    pub(crate) fn mail_turn(&self) -> &tokio::sync::Mutex<()> {
        &self.0.mail
    }

    pub(crate) fn ai_turn(&self) -> &tokio::sync::Mutex<()> {
        &self.0.ai
    }
}

/// A backup is being brought back while this exists.
pub(crate) struct Restoring(App);

impl Drop for Restoring {
    fn drop(&mut self) {
        self.0.0.restoring.send_modify(|running| *running -= 1);
    }
}

/// A panic elsewhere does not spoil what these locks guard: the store rolls
/// back an unfinished transaction, and the refresh status is plain data.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A short code for a text, the same in every version (64-bit FNV-1a). It tells
/// texts apart, and hides nothing.
pub(crate) fn short_code(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// A short code for a folder, whichever way its path is written.
pub(crate) fn folder_code(folder: &Path) -> String {
    let full = std::fs::canonicalize(folder).or_else(|_| std::path::absolute(folder));
    short_code(&full.as_deref().unwrap_or(folder).to_string_lossy())
}

/// Runs a change of several steps to its end. The server drops a request when
/// the browser hangs up, as on a reload, and the change must not stop halfway.
pub(crate) async fn to_the_end<T: Send + 'static>(
    change: impl Future<Output = Result<T, Problem>> + Send + 'static,
) -> Result<T, Problem> {
    tokio::spawn(change)
        .await
        .unwrap_or_else(|_| Err(Problem::new(Kind::Internal, WENT_WRONG)))
}

/// Runs blocking work. A panic in it becomes a problem to report.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Problem> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| Problem::new(Kind::Internal, WENT_WRONG))
}
