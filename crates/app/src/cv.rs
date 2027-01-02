//! The user's CV: reading it, keeping what was read, and checking it.

use jiff::{Timestamp, ZonedDateTime};
use jobhelm_core::{CvInfo, Posting};
use jobhelm_cv::{CvReview, CvText};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{App, Kind, Problem, jobs, state::blocking};

/// A saved CV with its text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct SavedCv {
    /// Which one it is.
    #[serde(flatten)]
    pub info: CvInfo,
    /// Its text, as employers' systems are likely to see it.
    pub text: String,
}

/// A CV as text.
#[derive(Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct PastedCv {
    /// The whole text.
    pub text: String,
}

/// A note to keep with a CV.
#[derive(Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvAnswerChange {
    /// The question, word for word.
    pub question: String,
    /// The note. An empty one is removed.
    pub answer: String,
    /// The `updated_at` of the note that was shown, or `null` when there was none.
    #[serde(deserialize_with = "Option::deserialize")]
    #[ts(type = "string | null")]
    pub based_on: Option<Timestamp>,
}

/// A word the CV check asked about.
#[derive(Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvWord {
    /// The word.
    pub word: String,
}

/// A word the user said is right, under the word.
const ACCEPTED: &str = "cv_word:";

/// Words the user said are right, such as names of products.
pub async fn accepted_words(app: &App) -> Result<Vec<String>, Problem> {
    let words = app.with_store(|store| store.list::<bool>(ACCEPTED)).await?;
    Ok(words.into_iter().map(|(word, _)| word).collect())
}

/// Remembers that a word is right, or with `false` that it is not after all.
pub async fn accept_word(app: &App, word: &str, right: bool) -> Result<(), Problem> {
    let word = word.trim().to_lowercase();
    if word.is_empty() || word.contains(char::is_whitespace) {
        return Err(Problem::invalid("Choose one word."));
    }
    app.with_store(move |store| {
        let key = format!("{ACCEPTED}{word}");
        if right {
            store.put(&key, &true)
        } else {
            store.remove(&key)
        }
    })
    .await
}

/// What a CV is called.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvName {
    /// The name.
    pub name: String,
}

/// A job to check the CV against, or to write for.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct JobChoice {
    /// The CV. Left out, it is the main one.
    #[serde(default)]
    #[ts(optional, type = "number | null")]
    pub cv_id: Option<i64>,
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

/// A CV as it arrived: a file, or pasted text.
pub enum Arrived {
    /// A file and its name.
    File(String, Vec<u8>),
    /// Text.
    Text(String),
}

impl Arrived {
    /// Reads it. The layout is kept too, since it is part of a review.
    async fn read(self) -> Result<CvText, Problem> {
        match self {
            Self::File(name, bytes) => {
                // Some browsers send a whole path.
                let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
                read(name.to_owned(), bytes).await
            }
            Self::Text(text) => {
                jobhelm_cv::from_text(&text).map_err(|error| Problem::invalid(error.to_string()))
            }
        }
    }
}

/// Every saved CV, without its text.
pub async fn list(app: &App) -> Result<Vec<CvInfo>, Problem> {
    app.with_store(|store| store.cvs()).await
}

/// One saved CV.
pub async fn get(app: &App, id: i64) -> Result<SavedCv, Problem> {
    let (info, cv) = find(app, Some(id)).await?;
    Ok(SavedCv {
        info,
        text: cv.text,
    })
}

/// Saves another CV, named after its file.
pub async fn add(app: &App, arrived: Arrived) -> Result<SavedCv, Problem> {
    let cv = arrived.read().await?;
    let name = cv.file_name.rsplit_once('.').map_or("", |(name, _)| name);
    let name = if name.trim().is_empty() {
        "My CV"
    } else {
        name
    }
    .to_owned();
    app.with_store(move |store| {
        let info = store.add_cv(&name, &cv.file_name, &cv, Timestamp::now())?;
        Ok(SavedCv {
            info,
            text: cv.text,
        })
    })
    .await
}

/// Replaces what a CV says. When the new file cannot be read, or the CV has
/// changed since `based_on`, the old text stays.
pub async fn replace(
    app: &App,
    id: i64,
    arrived: Arrived,
    based_on: Timestamp,
) -> Result<SavedCv, Problem> {
    let cv = arrived.read().await?;
    app.with_store(move |store| {
        let info = store.replace_cv(id, &cv.file_name, &cv, based_on, Timestamp::now())?;
        Ok(SavedCv {
            info,
            text: cv.text,
        })
    })
    .await
}

/// Reads a CV file without keeping it.
pub(crate) async fn read(file_name: String, bytes: Vec<u8>) -> Result<CvText, Problem> {
    blocking(move || jobhelm_cv::read(&bytes, &file_name))
        .await?
        .map_err(|error| Problem::invalid(error.to_string()))
}

/// Checks the saved CV, against a job when one is chosen.
pub async fn review(app: &App, choice: JobChoice) -> Result<CvReview, Problem> {
    let cv = find(app, choice.cv_id).await?.1;
    let job = chosen_job(app, choice).await?;
    check(app, cv, job.map(|job| job.without_company())).await
}

/// Checks a CV as of this year, without asking about words the user said are right.
pub(crate) async fn check(app: &App, cv: CvText, job: Option<String>) -> Result<CvReview, Problem> {
    let this_year = ZonedDateTime::now().year();
    let accepted = accepted_words(app).await?;
    blocking(move || jobhelm_cv::review(&cv, job.as_deref(), this_year, &accepted)).await
}

/// The text of a CV, or a request to add one.
pub(crate) async fn text(app: &App, id: Option<i64>) -> Result<String, Problem> {
    Ok(find(app, id).await?.1.text)
}

/// This CV, or the main one.
async fn find(app: &App, id: Option<i64>) -> Result<(CvInfo, CvText), Problem> {
    app.with_store(move |store| store.cv(id))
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
    // Comparing with the title alone would look like a result, and not be one. A
    // text from before is fine, even if a newer one could not be fetched.
    if opened.job.posting.description.trim().is_empty() {
        return Err(opened.description_error.map_or_else(
            || {
                Problem::new(
                    Kind::NeedsText,
                    "This job has no description here. Open the posting, copy its text, and use \
                     that instead.",
                )
            },
            |error| Problem::new(Kind::Outside, error),
        ));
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

/// Fails when what is stored about words and CVs is not what this module writes.
pub(crate) fn check_settings(store: &jobhelm_core::Store) -> Result<(), jobhelm_core::StoreError> {
    store.list::<bool>(ACCEPTED)?;
    for cv in store.cvs()? {
        store.cv::<CvText>(Some(cv.id))?;
    }
    Ok(())
}
