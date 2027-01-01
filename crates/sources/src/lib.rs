//! Reads public job boards into [`Posting`](jobhelm_core::Posting)s.
//!
//! ```no_run
//! # async fn example() -> Result<(), jobhelm_sources::SourceError> {
//! use jobhelm_sources::{Board, Client};
//!
//! let client = Client::new()?;
//! if let Some(board) = Board::from_url("https://boards.greenhouse.io/acme") {
//!     let read = client.read(&board, None).await?;
//!     println!("{} postings", read.postings.len());
//! }
//! # Ok(())
//! # }
//! ```
//!
//! Only documented public endpoints are used, never a page behind a login.
//! `README.md` in this crate lists each source, its documentation, and its terms.
//! Everything a source sends is untrusted: text is reduced to plain text without
//! control or direction-changing characters, and only `https` links are kept.

mod adapters;
mod board;
mod catalog;
mod client;
mod error;
mod level;
mod net;
mod text;

pub use board::Board;
pub use catalog::{CatalogEntry, catalog};
pub use client::{BoardRead, Client};
pub use error::SourceError;
pub use level::level_of;
