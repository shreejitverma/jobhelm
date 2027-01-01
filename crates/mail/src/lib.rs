//! Reads employer replies from a mailbox, without changing anything in it.
//!
//! - **Read-only.** Folders are opened with `EXAMINE` and messages are fetched
//!   with `BODY.PEEK`, so nothing is sent, moved, deleted, or marked as read.
//! - **Private.** Sender and subject decide what is job mail. The body of any
//!   other message is never downloaded. Nothing here logs a message or a password.
//! - **Nothing is skipped after a failure.** A folder gives a [`Checkpoint`]
//!   only when all of it was read. Save it after the replies are stored, so an
//!   interruption means "read again" and never "missed".

mod classify;
mod error;
mod filter;
mod folders;
mod imap;
mod message;
mod pattern;
mod providers;
mod sync;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod text;

pub use classify::classify;
pub use error::MailError;
pub use filter::is_job_mail;
pub use providers::{HostError, choose_host};
pub use sync::{Account, Checkpoint, FolderRead, SyncOptions, sync, test_login};
