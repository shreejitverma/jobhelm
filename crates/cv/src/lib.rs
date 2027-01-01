//! Reads CVs and checks them, without AI and without the network.
//!
//! [`read`] turns an uploaded file into text. Uploads are untrusted: size, decompressed
//! size, pages, and time are limited, and a parser that panics or hangs gives an error.
//! [`review`] checks that text. The same CV always gets the same review.
//! The checks and their weights are listed in `docs/CV_CHECKS.md`.

mod dictionary;
mod model;
mod questions;
mod read;
mod review;
pub mod terms;
mod words;

pub use dictionary::is_english_word;
pub use model::*;
pub use questions::{CvQuestion, CvQuestionSet, CvWorkKind, questions};
pub use read::{CvError, MAX_FILE_BYTES, MAX_PAGES, MAX_TEXT_CHARS, from_text, read};
pub use review::{Check, Evidence, checks, review};
