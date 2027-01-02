//! What a CV reads as, and what a review says about it.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The kind of file a CV came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum CvFormat {
    /// A PDF.
    Pdf,
    /// A Word document.
    Docx,
    /// Markdown.
    Markdown,
    /// Plain text, or text the user typed.
    Text,
}

/// How the file was laid out, as far as the reader could tell.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvLayout {
    /// Number of pages; only a PDF has a reliable count.
    pub pages: Option<u32>,
    /// Text stands side by side in columns.
    pub columns: bool,
    /// Tables with more than one column.
    pub tables: u32,
    /// Characters of text inside those tables.
    pub table_characters: u32,
    /// Text boxes that hold text.
    pub text_boxes: u32,
    /// A picture about the size and shape of a portrait, on the first page.
    pub portrait: bool,
    /// Pages that are mostly a picture, with little or no text of their own.
    pub picture_pages: u32,
    /// Characters the file shows but does not say what they are.
    pub unreadable_characters: u32,
    /// Text from the page header and footer, which some systems skip.
    pub header_footer: String,
}

/// The text of a CV, and what is known about its layout.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvText {
    /// The name of the file it came from.
    pub file_name: String,
    /// The kind of file it came from.
    pub format: CvFormat,
    /// The text, in reading order, one line per line. Bullets start with `- `.
    pub text: String,
    /// How the file was laid out.
    #[serde(default)]
    pub layout: CvLayout,
}

// A CV is private, and `{:?}` ends up in logs.
impl std::fmt::Debug for CvText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CvText")
            .field("format", &self.format)
            .field("characters", &self.text.chars().count())
            .finish_non_exhaustive()
    }
}

/// How much a finding matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum CvSeverity {
    /// Likely to lose the reader, or the software, something important.
    High,
    /// Worth fixing before sending.
    Medium,
    /// A smaller improvement.
    Low,
    /// Good to know; costs no points.
    Info,
}

/// The part of the score a finding belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum CvGroup {
    /// An employer can reach the person.
    Contact,
    /// The text comes out of the file whole and in order.
    Readable,
    /// Sections are there, under names software recognises.
    Sections,
    /// Dates are there, clear, and consistent.
    Dates,
    /// The writing has no slips, and says what the person did and what came of it.
    Writing,
    /// Personal details that many employers should not see are left out.
    Privacy,
}

impl CvGroup {
    /// Every group, in the order a review shows them.
    pub const ALL: [Self; 6] = [
        Self::Writing,
        Self::Contact,
        Self::Readable,
        Self::Sections,
        Self::Dates,
        Self::Privacy,
    ];

    /// Points the group is worth. They add up to 100.
    #[must_use]
    pub const fn points(self) -> u32 {
        match self {
            Self::Writing => 35,
            Self::Readable => 20,
            Self::Contact | Self::Sections => 15,
            Self::Dates => 10,
            Self::Privacy => 5,
        }
    }

    /// What the group checks, in plain words.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Contact => "An employer can contact you",
            Self::Readable => "Software can read the file",
            Self::Sections => "Sections are easy to find",
            Self::Dates => "Dates are clear",
            Self::Writing => "Your writing is clear and correct",
            Self::Privacy => "Private details are left out",
        }
    }
}

/// Where in the CV a finding is.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvPlace {
    /// Line of the extracted text, counted from 1.
    pub line: u32,
    /// The section it is in, as the CV names it; empty before the first heading.
    pub section: String,
    /// The start of the line.
    pub excerpt: String,
}

impl std::fmt::Debug for CvPlace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CvPlace")
            .field("line", &self.line)
            .finish_non_exhaustive()
    }
}

/// One thing to fix or know.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvFinding {
    /// Stable name of the check, such as `email_missing`.
    pub code: String,
    /// The part of the score it belongs to.
    pub group: CvGroup,
    /// How much it matters.
    pub severity: CvSeverity,
    /// What was found.
    pub message: String,
    /// What to do about it.
    pub fix: String,
    /// Where it is, in words; empty when it concerns the whole CV.
    #[serde(rename = "where")]
    pub location: String,
    /// Where it is, line by line, when known; at most five places.
    pub places: Vec<CvPlace>,
    /// The words a `spelling` or `check_words` finding is about, as the CV writes them, so that
    /// the person can say one is right; empty for others.
    pub words: Vec<String>,
    /// Points it took off the score.
    pub points: u32,
}

impl std::fmt::Debug for CvFinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CvFinding")
            .field("code", &self.code)
            .field("points", &self.points)
            .field("places", &self.places)
            .finish_non_exhaustive()
    }
}

/// How one group contributed to the score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvGroupScore {
    /// The group.
    pub group: CvGroup,
    /// What the group checks.
    pub label: String,
    /// Points earned.
    pub earned: u32,
    /// Points the group is worth.
    pub possible: u32,
}

/// How strongly a job text asks for something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum CvImportance {
    /// Listed as a requirement.
    Required,
    /// Listed as a bonus.
    Preferred,
    /// Named elsewhere in the text.
    Mentioned,
}

/// How sure it is that a job text asks for something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum CvConfidence {
    /// A known skill, tool, or qualification, in a part of the text about the work.
    Clear,
    /// A broad word, an abbreviation, or a phrase that could also be something else. Or the CV
    /// may have it, and does not say so clearly.
    Possible,
}

/// A skill, tool, or qualification a job text names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvKeyword {
    /// The term, as the job text writes it.
    pub term: String,
    /// How strongly the job text asks for it.
    pub importance: CvImportance,
    /// How sure it is that the job text asks for it.
    pub confidence: CvConfidence,
    /// JobHelm found it in the CV.
    pub in_cv: bool,
    /// The line of the CV in which it was found.
    pub line: Option<String>,
    /// How many times the job text names it.
    pub mentions: u32,
    /// Other terms the job text accepts in its place.
    pub alternatives: Vec<String>,
    /// What the CV says instead, when that may be the same: "driving licence" for a full one. The
    /// person may have the exact thing and not say so.
    pub general: Option<String>,
}

/// A CV next to a job text. It does not change the score.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvJobMatch {
    /// What the job text asks for: clear terms first, and then what it stresses most. A term is left out when the CV has one of
    /// its alternatives instead.
    pub keywords: Vec<CvKeyword>,
    /// How many of the clear terms JobHelm found in the CV, in percent; empty when none is clear. A third to
    /// a half is common; see `advice`.
    pub coverage: Option<u32>,
    /// What to do with the list, in plain words.
    pub advice: String,
}

/// The result of checking a CV.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvReview {
    /// From 0 to 100: the sum of what each group earned.
    pub score: u32,
    /// How each group contributed.
    pub groups: Vec<CvGroupScore>,
    /// What to fix, most important first.
    pub findings: Vec<CvFinding>,
    /// Terms of the job text that JobHelm found in the CV, most stressed first; empty without a job text.
    pub matched: Vec<String>,
    /// Clear terms of the job text that JobHelm did not find in the CV, most stressed first. That
    /// is about words, and says nothing about what the person has.
    pub missing: Vec<String>,
    /// Terms the job text may ask for, or the CV may have. JobHelm is not sure of these, so show
    /// them as a question, and not as something that was not found.
    pub possible: Vec<String>,
    /// More about those terms, when a job text was given.
    pub job: Option<CvJobMatch>,
    /// What the score is, and is not.
    pub note: String,
}
