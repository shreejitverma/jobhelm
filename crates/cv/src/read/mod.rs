//! Turning an uploaded file into text, safely.

mod direction;
mod docx;
mod guard;
mod markdown;
mod pdf;
mod plain;

use crate::model::{CvFormat, CvLayout, CvText};
use guard::Deadline;
use std::time::Duration;
use thiserror::Error;

/// Largest file accepted.
pub const MAX_FILE_BYTES: usize = 10 * 1024 * 1024;
/// Most pages accepted in a PDF.
pub const MAX_PAGES: usize = 50;
/// Most text accepted, in characters, with the page header and footer. A long academic CV has
/// about 60,000.
pub const MAX_TEXT_CHARS: usize = 300_000;

const TIME_LIMIT: Duration = Duration::from_secs(20);

/// Why a file could not be read. Each message says what to do next.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CvError {
    /// The file has no content.
    #[error("This file is empty. Choose another file.")]
    Empty,
    /// The file, or what it unpacks to, is too large.
    #[error(
        "This file is too large to be a CV. Save a smaller copy, without large pictures, and try again."
    )]
    TooLarge,
    /// The PDF has too many pages.
    #[error(
        "This PDF has {0} pages, and JobHelm reads up to {MAX_PAGES}. Save only the CV pages and try again."
    )]
    TooManyPages(usize),
    /// A PDF with pictures of text, but no text.
    #[error(
        "JobHelm found no text in this PDF. It looks like a scan or a picture, so employers' software may not read it either. Export it again from the program you wrote it in, or type the text into a new document."
    )]
    Scan,
    /// A PDF with text in fonts that do not say which letters they hold.
    #[error(
        "JobHelm can see text in this PDF, but not which letters it is. Employers' software may not read it either. Export it again with a common font such as Arial or Calibri."
    )]
    UnknownLetters,
    /// The file is locked with a password or restrictions.
    #[error(
        "This PDF is protected, so JobHelm did not read it. Save a copy without a password or restrictions and try again."
    )]
    Protected,
    /// A kind of file that is not supported.
    #[error("JobHelm cannot read {0}. Save the CV as PDF or DOCX and try again.")]
    Unsupported(&'static str),
    /// The content is broken, or not what the name says.
    #[error(
        "JobHelm could not read this file. It may be damaged. Open it, save it again as PDF or DOCX, and try again."
    )]
    Damaged,
    /// Reading took too long.
    #[error(
        "Reading this file took too long, so JobHelm stopped. Save it again as PDF or DOCX and try again."
    )]
    TimedOut,
    /// Earlier files are still being read.
    #[error("JobHelm is still busy with other files. Wait a minute and try again.")]
    Busy,
}

/// Reads the text of a CV from a PDF, DOCX, Markdown, or plain text file.
///
/// The content decides the kind of file, and the name only tells Markdown from plain text.
/// This blocks for up to 20 seconds, so call it from a blocking task.
pub fn read(bytes: &[u8], file_name: &str) -> Result<CvText, CvError> {
    if bytes.is_empty() {
        return Err(CvError::Empty);
    }
    if bytes.len() > MAX_FILE_BYTES {
        return Err(CvError::TooLarge);
    }
    let format = detect(bytes, file_name)?;
    let input = bytes.to_vec();
    let (text, layout) = guard::run(TIME_LIMIT, move |deadline| parse(format, input, deadline))?;
    finish(&text, layout, format, file_name)
}

/// Wraps text the user typed or pasted.
pub fn from_text(text: &str) -> Result<CvText, CvError> {
    finish(text, CvLayout::default(), CvFormat::Text, "")
}

fn parse(
    format: CvFormat,
    bytes: Vec<u8>,
    deadline: &Deadline,
) -> Result<(String, CvLayout), CvError> {
    match format {
        CvFormat::Pdf => pdf::read(bytes, deadline),
        CvFormat::Docx => docx::read(&bytes, deadline),
        CvFormat::Markdown => {
            let source = plain::decode(&bytes)?;
            if source.chars().count() > MAX_TEXT_CHARS {
                return Err(CvError::TooLarge);
            }
            Ok(markdown::to_text(&source))
        }
        CvFormat::Text => Ok((plain::decode(&bytes)?, CvLayout::default())),
    }
}

fn finish(
    text: &str,
    layout: CvLayout,
    format: CvFormat,
    file_name: &str,
) -> Result<CvText, CvError> {
    let text = plain::tidy(text);
    if text.is_empty() && layout.header_footer.is_empty() {
        return Err(match format {
            CvFormat::Pdf if layout.unreadable_characters > 20 => CvError::UnknownLetters,
            CvFormat::Pdf => CvError::Scan,
            _ => CvError::Empty,
        });
    }
    if text.chars().count() + layout.header_footer.chars().count() > MAX_TEXT_CHARS {
        return Err(CvError::TooLarge);
    }
    Ok(CvText {
        file_name: file_name.to_owned(),
        format,
        text,
        layout,
    })
}

fn detect(bytes: &[u8], file_name: &str) -> Result<CvFormat, CvError> {
    let extension = file_name
        .rsplit_once('.')
        .map_or_default(|(_, extension)| extension.to_ascii_lowercase());
    let start = &bytes[..bytes.len().min(1024)];
    if start.windows(5).any(|window| window == b"%PDF-") {
        return Ok(CvFormat::Pdf);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return match extension.as_str() {
            "odt" => Err(CvError::Unsupported("OpenDocument files")),
            "pages" => Err(CvError::Unsupported("Pages files")),
            _ => Ok(CvFormat::Docx),
        };
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return Err(CvError::Unsupported("old or protected Word files"));
    }
    if bytes.starts_with(b"{\\rtf") {
        return Err(CvError::Unsupported("RTF files"));
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG") {
        return Err(CvError::Unsupported("pictures"));
    }
    match extension.as_str() {
        "md" | "markdown" => Ok(CvFormat::Markdown),
        "txt" | "text" | "" => Ok(CvFormat::Text),
        "pdf" | "docx" => Err(CvError::Damaged),
        _ => Err(CvError::Unsupported("this kind of file")),
    }
}
