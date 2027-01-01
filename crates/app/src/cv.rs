//! The user's CV: reading it, keeping what was read, and checking it.

use jiff::ZonedDateTime;
use jobhelm_core::Posting;
use jobhelm_cv::{CvReview, CvText};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{App, Kind, Problem, jobs, state::blocking};

/// The setting that holds the whole [`CvText`]: its layout is part of a review.
/// The file itself is not kept.
const CV: &str = "cv";

/// The saved CV.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct SavedCv {
    /// The name of the file it came from.
    pub file_name: String,
    /// Its text, as employers' systems are likely to see it.
    pub text: String,
}

impl From<CvText> for SavedCv {
    fn from(cv: CvText) -> Self {
        Self {
            file_name: cv.file_name,
            text: cv.text,
        }
    }
}

/// A CV as text.
#[derive(Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct PastedCv {
    /// The whole text.
    pub text: String,
}

/// A job to check the CV against, or to write for.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct JobChoice {
    /// A job in the list.
    #[serde(default)]
    #[ts(optional, type = "number | null")]
    pub job_id: Option<i64>,
    /// A pasted description, which counts when both are given.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub job_description: Option<String>,
}

/// A job to compare with or write for.
pub(crate) struct ChosenJob {
    /// All that is known about it.
    pub text: String,
    /// The employer, when it is a job in the list.
    pub company: String,
}

impl ChosenJob {
    /// The text with the employer's name left out, since a CV does not need it
    /// and a comparison would call it a missing term. Only whole words are the
    /// name: an employer called Ro is not in "Route planning".
    pub(crate) fn without_company(&self) -> String {
        let name = self.company.trim();
        if name.is_empty() {
            return self.text.clone();
        }
        let mut kept = String::with_capacity(self.text.len());
        let mut from = 0;
        for (at, _) in self.text.match_indices(name) {
            let end = at + name.len();
            let before = self.text[..at].chars().next_back();
            let after = self.text[end..].chars().next();
            if !before.is_some_and(char::is_alphanumeric)
                && !after.is_some_and(char::is_alphanumeric)
            {
                kept.push_str(&self.text[from..at]);
                from = end;
            }
        }
        kept.push_str(&self.text[from..]);
        kept
    }
}

impl From<Posting> for ChosenJob {
    fn from(posting: Posting) -> Self {
        Self {
            text: describe(&posting),
            company: posting.company,
        }
    }
}

/// The saved CV, if there is one.
pub async fn saved(app: &App) -> Result<Option<SavedCv>, Problem> {
    let cv = app.with_store(|store| store.get::<CvText>(CV)).await?;
    Ok(cv.map(SavedCv::from))
}

/// Reads a CV file and keeps what it says in place of the one before. When it
/// cannot be read, the one before stays.
pub async fn save(app: &App, file_name: &str, bytes: Vec<u8>) -> Result<SavedCv, Problem> {
    // Some browsers send a whole path.
    let file_name = file_name.rsplit(['/', '\\']).next().unwrap_or_default();
    keep(app, read(file_name.to_owned(), bytes).await?).await
}

/// Keeps pasted text as the CV.
pub async fn save_text(app: &App, text: String) -> Result<SavedCv, Problem> {
    let mut cv =
        jobhelm_cv::from_text(&text).map_err(|error| Problem::invalid(error.to_string()))?;
    "Pasted text".clone_into(&mut cv.file_name);
    keep(app, cv).await
}

async fn keep(app: &App, cv: CvText) -> Result<SavedCv, Problem> {
    let kept = cv.clone();
    app.with_store(move |store| store.put(CV, &kept)).await?;
    Ok(cv.into())
}

/// Reads a CV file without keeping it.
pub(crate) async fn read(file_name: String, bytes: Vec<u8>) -> Result<CvText, Problem> {
    blocking(move || jobhelm_cv::read(&bytes, &file_name))
        .await?
        .map_err(|error| Problem::invalid(error.to_string()))
}

/// Checks the saved CV, against a job when one is chosen.
pub async fn review(app: &App, choice: JobChoice) -> Result<CvReview, Problem> {
    let cv = kept(app).await?;
    let job = chosen_job(app, choice).await?;
    check(cv, job.map(|job| job.without_company())).await
}

/// Checks a CV as of this year.
pub(crate) async fn check(cv: CvText, job: Option<String>) -> Result<CvReview, Problem> {
    let this_year = ZonedDateTime::now().year();
    blocking(move || jobhelm_cv::review(&cv, job.as_deref(), this_year)).await
}

/// The saved CV's text, or a request to add one.
pub(crate) async fn text(app: &App) -> Result<String, Problem> {
    Ok(kept(app).await?.text)
}

async fn kept(app: &App) -> Result<CvText, Problem> {
    app.with_store(|store| store.get(CV))
        .await?
        .ok_or_else(|| Problem::new(Kind::Conflict, "Add your CV first."))
}

/// The chosen job, or `None` when none was chosen.
pub(crate) async fn chosen_job(app: &App, choice: JobChoice) -> Result<Option<ChosenJob>, Problem> {
    let pasted = choice
        .job_description
        .filter(|description| !description.trim().is_empty());
    if let Some(text) = pasted {
        return Ok(Some(ChosenJob {
            text,
            company: String::new(),
        }));
    }
    let Some(id) = choice.job_id else {
        return Ok(None);
    };
    let opened = jobs::open(app, id).await?;
    if let Some(error) = opened.description_error {
        // Comparing with the title alone would look like a result, and not be one.
        return Err(Problem::new(Kind::Outside, error));
    }
    Ok(Some(opened.job.posting.into()))
}

/// A posting as one text.
fn describe(posting: &Posting) -> String {
    [
        &posting.title,
        &posting.company,
        &posting.location,
        &posting.description,
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .map(String::as_str)
    .collect::<Vec<_>>()
    .join("\n")
}
