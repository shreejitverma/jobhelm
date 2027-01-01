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

/// Credits and licenses of the data embedded in this crate, as Markdown.
///
/// The licenses ask that these notices reach everyone who gets the data, so
/// the program must show them somewhere, for example under "About".
pub const THIRD_PARTY_NOTICES: &str = include_str!("../../../docs/THIRD_PARTY.md");

mod adapters;
mod board;
mod catalog;
mod client;
mod data;
mod directory;
mod error;
mod fold;
mod level;
mod net;
mod pay;
mod place;
mod text;

pub use board::Board;
pub use catalog::{CatalogEntry, catalog};
pub use client::{BoardRead, Client};
pub use directory::search_directory;
pub use error::SourceError;
pub use level::{LEVEL_RULE, level_of};
pub use place::{Country, CountryCode, Match, Place, Spot, countries, matches, place_of};
