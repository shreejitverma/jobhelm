//! The user's CV: reading it, keeping its text, and checking it.

use std::sync::Arc;

use jobhelm_core::{Posting, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::{App, Kind, Problem, services::ReadCv, state::blocking};

const CV: &str = "cv";

/// What is kept of the CV. The file itself is not.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    file_name: String,
    text: String,
    document: Value,
}

/// The saved CV.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct SavedCv {
    /// The name of the file it came from.
    pub file_name: String,
    /// Its text, as employers' systems are likely to see it.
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

/// The saved CV, if there is one.
pub async fn saved(app: &App) -> Result<Option<SavedCv>, Problem> {
    let kept = app.with_store(|store| store.get::<Kept>(CV)).await?;
    Ok(kept.map(|kept| SavedCv {
        file_name: kept.file_name,
        text: kept.text,
    }))
}

/// Reads a CV file and keeps it in place of the one before. When it cannot be
/// read, the one before stays.
pub async fn save(app: &App, file_name: &str, bytes: Vec<u8>) -> Result<SavedCv, Problem> {
    // Some browsers send a whole path.
    let file_name = file_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned();
    let cv = read(app, file_name.clone(), bytes).await?;
    let saved = SavedCv {
        file_name,
        text: cv.text,
    };
    let kept = Kept {
        file_name: saved.file_name.clone(),
        text: saved.text.clone(),
        document: cv.document,
    };
    app.with_store(move |store| store.put(CV, &kept)).await?;
    Ok(saved)
}

/// Reads a CV file without keeping it.
pub(crate) async fn read(app: &App, file_name: String, bytes: Vec<u8>) -> Result<ReadCv, Problem> {
    if bytes.is_empty() {
        return Err(Problem::invalid("That file is empty. Choose another one."));
    }
    let services = Arc::clone(app.services());
    blocking(move || services.read_cv(&bytes, &file_name))
        .await
        .map_err(|_| {
            Problem::invalid("JobHelm could not read that file. Save it in another format first.")
        })?
        .map_err(|error| Problem::invalid(error.0))
}

/// Checks the saved CV, against a job when one is chosen.
pub async fn review(app: &App, choice: JobChoice) -> Result<Value, Problem> {
    let job = job_text(app, choice).await?;
    let kept = kept(app).await?;
    review_document(app, kept.document, job).await
}

/// Checks a CV that was read before.
pub(crate) async fn review_document(
    app: &App,
    document: Value,
    job: Option<String>,
) -> Result<Value, Problem> {
    let services = Arc::clone(app.services());
    let review = blocking(move || services.review_cv(&document, job.as_deref())).await?;
    review.map_err(|error| Problem::new(Kind::Internal, error.0))
}

/// The saved CV's text, or a request to add one.
pub(crate) async fn text(app: &App) -> Result<String, Problem> {
    Ok(kept(app).await?.text)
}

async fn kept(app: &App) -> Result<Kept, Problem> {
    app.with_store(|store| store.get(CV))
        .await?
        .ok_or_else(|| Problem::new(Kind::Conflict, "Add your CV first."))
}

/// The text of the chosen job, or `None` when none was chosen.
pub(crate) async fn job_text(app: &App, choice: JobChoice) -> Result<Option<String>, Problem> {
    let pasted = choice
        .job_description
        .filter(|description| !description.trim().is_empty());
    if pasted.is_some() {
        return Ok(pasted);
    }
    let Some(id) = choice.job_id else {
        return Ok(None);
    };
    let job = app
        .with_store(move |store| store.job(id)?.ok_or(StoreError::NotFound("job")))
        .await?;
    Ok(Some(describe(&job.posting)))
}

/// A posting as one text.
pub(crate) fn describe(posting: &Posting) -> String {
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
