//! Optional help from an AI provider the user connected.

use jobhelm_ai::{CvAdvice, FactWarning, SuggestedModel, check_facts};
use jobhelm_core::{Store, StoreError};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    App, Kind, Problem,
    cv::{self, ChosenJob, JobChoice},
    secrets::{Secret, forget},
    services::{AiConnection, AiProvider},
    state::lock,
};

/// The setting.
pub(crate) const AI: &str = "ai";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Settings {
    provider: AiProvider,
    model: String,
    base_url: Option<String>,
    /// Kept here so that showing the status never opens the password store.
    has_key: bool,
}

/// The AI connection, without its key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct AiStatus {
    /// The kind of provider, or `null` when none is connected.
    pub provider: Option<AiProvider>,
    /// The model's name.
    pub model: Option<String>,
    /// Where it runs, when the user chose that.
    pub base_url: Option<String>,
    /// True when a key is saved. The key itself is never shown.
    pub has_key: bool,
    /// What to know about the change that was just made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub warning: Option<String>,
}

/// A change to the AI connection.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct AiUpdate {
    /// The kind of provider, or `null` to disconnect and forget the key.
    // Leaving it out is an error: a request cut short must not disconnect.
    #[serde(deserialize_with = "Option::deserialize")]
    pub provider: Option<AiProvider>,
    /// The model's name.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub model: Option<String>,
    /// Where it runs. Needed for `open_ai_compatible`.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub base_url: Option<String>,
    /// A new key. Leave it out to keep the saved one, as long as the provider
    /// and its address stay the same. An empty one removes it.
    #[serde(default)]
    #[ts(optional, type = "string | null")]
    pub key: Option<Secret>,
}

/// What to write, and for which job.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct AiRequest {
    /// The job it is for.
    #[serde(flatten)]
    pub job: JobChoice,
    /// What the user wants in a cover letter.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub notes: Option<String>,
    /// The question to answer.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub question: Option<String>,
}

/// A draft for the user to check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct AiText {
    /// The draft.
    pub text: String,
    /// What it claims and the user's own words do not.
    pub warnings: Vec<FactWarning>,
}

/// The AI connection, without its key.
pub async fn status(app: &App) -> Result<AiStatus, Problem> {
    let settings = app.with_store(|store| store.get::<Settings>(AI)).await?;
    Ok(
        settings.map_or_else(AiStatus::default, |settings| AiStatus {
            provider: Some(settings.provider),
            model: Some(settings.model),
            base_url: settings.base_url,
            has_key: settings.has_key,
            warning: None,
        }),
    )
}

/// Connects an AI provider, changes it, or disconnects it.
pub async fn update(app: &App, update: AiUpdate) -> Result<AiStatus, Problem> {
    let _turn = app.ai_turn().lock().await;
    let before = app.with_store(|store| store.get::<Settings>(AI)).await?;
    let Some(provider) = update.provider else {
        let warning = replace(app, before, None, KeyChange::Forget).await?;
        return Ok(AiStatus {
            warning,
            ..status(app).await?
        });
    };
    let model = update.model.unwrap_or_default().trim().to_owned();
    if model.is_empty() {
        return Err(Problem::invalid("Enter the name of the AI model."));
    }
    let base_url = match provider {
        AiProvider::Anthropic => None,
        AiProvider::OpenAiCompatible => {
            let url = update.base_url.unwrap_or_default();
            Some(url.trim().trim_end_matches('/').to_owned())
        }
    };
    // A saved key only ever goes to the address it was entered for.
    let same_place = before
        .as_ref()
        .is_some_and(|before| before.provider == provider && before.base_url == base_url);
    let kept_key = same_place && before.as_ref().is_some_and(|before| before.has_key);
    let key = match update.key {
        Some(key) if key.is_blank() => KeyChange::Forget,
        Some(key) => KeyChange::Save(key),
        None if kept_key => KeyChange::Keep,
        None => KeyChange::Forget,
    };
    let has_key = !matches!(key, KeyChange::Forget);
    if provider == AiProvider::Anthropic && !has_key {
        return Err(Problem::invalid("Enter your Anthropic API key."));
    }
    app.services()
        .check_ai(&AiConnection {
            provider,
            model: model.clone(),
            base_url: base_url.clone(),
            key: match &key {
                KeyChange::Save(key) => Some(key.clone()),
                // Reading the saved key may ask the user for permission, and it
                // was checked when it was saved.
                KeyChange::Keep => Some(Secret::new("saved")),
                KeyChange::Forget => None,
            },
        })
        .map_err(|error| Problem::invalid(error.0))?;
    let settings = Settings {
        provider,
        model,
        base_url,
        has_key,
    };
    let warning = replace(app, before, Some(settings), key).await?;
    Ok(AiStatus {
        warning,
        ..status(app).await?
    })
}

enum KeyChange {
    Save(Secret),
    Keep,
    Forget,
}

/// Until a new key is saved or the old one is gone, the old settings stay
/// without a key. If it stops halfway, no key is used with an address it does
/// not belong to. When the password store refuses, the key is still the old
/// one, and so the old settings return. Returns what to tell the user when an
/// old key stays behind.
async fn replace(
    app: &App,
    before: Option<Settings>,
    after: Option<Settings>,
    key: KeyChange,
) -> Result<Option<String>, Problem> {
    app.with_secrets_and_store(move |secrets, store| {
        let old = before
            .as_ref()
            .filter(|before| before.has_key)
            .map(key_name);
        let new = after.as_ref().filter(|after| after.has_key).map(key_name);
        let without_key = before.clone().map(|before| Settings {
            has_key: false,
            ..before
        });
        let changed = match (key, old) {
            (KeyChange::Save(key), old) => {
                save(&mut lock(store), without_key.as_ref())?;
                let new = new.unwrap_or_default();
                let saved = secrets.set(&new, &key);
                // The old key is of no use any more. One that stays behind can
                // only ever go to its own provider.
                saved.map(|()| forget(secrets, old.filter(|old| *old != new)))
            }
            (KeyChange::Forget, Some(old)) => {
                save(&mut lock(store), without_key.as_ref())?;
                secrets.delete(&old).map(|()| None)
            }
            // No key changes, so the password store is not needed. A model on this
            // computer works where there is none.
            (KeyChange::Keep, _) => Ok(None),
            (KeyChange::Forget, None) => {
                // A change that stopped halfway can have left its key behind.
                let left = before.as_ref().map(key_name);
                let warning = forget(secrets, left.clone());
                let is_there = left.is_some_and(|left| matches!(secrets.get(&left), Ok(Some(_))));
                Ok(warning.filter(|_| is_there))
            }
        };
        let settings = if changed.is_ok() { after } else { before };
        save(&mut lock(store), settings.as_ref())?;
        changed.map_err(Problem::from)
    })
    .await
}

/// The name of the key that is saved now, if there is one.
/// The name of a key that no settings belong to is not known.
pub(crate) fn saved_key_name(store: &Store) -> Result<Option<String>, StoreError> {
    let settings: Option<serde_json::Value> = store.get(AI)?;
    let settings = settings.and_then(|settings| serde_json::from_value::<Settings>(settings).ok());
    Ok(settings
        .filter(|settings| settings.has_key)
        .map(|settings| key_name(&settings)))
}

/// The name of a key in the password store. It holds the whole destination, so
/// a changed address never finds the key of another.
fn key_name(settings: &Settings) -> String {
    let address = settings.base_url.as_deref().unwrap_or("its own address");
    format!("ai:{:?} at {address}", settings.provider)
}

fn save(store: &mut Store, settings: Option<&Settings>) -> Result<(), StoreError> {
    match settings {
        Some(settings) => store.put(AI, settings),
        None => store.remove(AI),
    }
}

/// Models to offer in the settings.
#[must_use]
pub fn suggested_models(app: &App) -> &'static [SuggestedModel] {
    app.services().suggested_models()
}

/// Suggests better wording for the saved CV.
pub async fn improve_cv(app: &App, request: AiRequest) -> Result<CvAdvice, Problem> {
    let task = Task::prepare(app, request.job).await?;
    let advice = app
        .services()
        .improve_cv(&task.ai, &task.cv, &task.job.text);
    Ok(advice.await?)
}

/// Drafts a cover letter.
pub async fn cover_letter(app: &App, request: AiRequest) -> Result<AiText, Problem> {
    let task = Task::prepare(app, request.job).await?;
    let notes = request.notes.unwrap_or_default();
    let text = app
        .services()
        .cover_letter(&task.ai, &task.cv, &task.job.text, notes.trim())
        .await?;
    Ok(task.checked(text, &notes))
}

/// Drafts an answer to a question on an application form.
pub async fn answer(app: &App, request: AiRequest) -> Result<AiText, Problem> {
    let question = request.question.unwrap_or_default().trim().to_owned();
    if question.is_empty() {
        return Err(Problem::invalid("Enter the question to answer."));
    }
    let task = Task::prepare(app, request.job).await?;
    let text = app
        .services()
        .answer(&task.ai, &task.cv, &task.job.text, &question)
        .await?;
    Ok(task.checked(text, ""))
}

/// What every request to the provider needs.
struct Task {
    ai: AiConnection,
    cv: String,
    job: ChosenJob,
}

impl Task {
    async fn prepare(app: &App, choice: JobChoice) -> Result<Self, Problem> {
        let ai = connection(app).await?;
        let cv = cv::text(app, choice.cv_id).await?;
        let job = cv::chosen_job(app, choice)
            .await?
            .ok_or_else(|| Problem::invalid("Choose a job, or paste its description."))?;
        Ok(Self { ai, cv, job })
    }

    /// The draft, with a warning for each fact that the user did not give. The
    /// employer's name is expected. The rest of the posting is not a source: a
    /// skill that only the posting names is not one the user has.
    fn checked(&self, text: String, notes: &str) -> AiText {
        AiText {
            warnings: check_facts(&text, &[&self.cv, notes, &self.job.company]),
            text,
        }
    }
}

async fn connection(app: &App) -> Result<AiConnection, Problem> {
    let _turn = app.ai_turn().lock().await;
    let settings = app
        .with_store(|store| store.get::<Settings>(AI))
        .await?
        .ok_or_else(|| Problem::new(Kind::Conflict, "Connect an AI provider in Settings first."))?;
    let key = if settings.has_key {
        let name = key_name(&settings);
        let key = app.with_secrets(move |secrets| secrets.get(&name)).await?;
        Some(key.ok_or_else(|| {
            Problem::new(
                Kind::Conflict,
                "The AI key is missing. Enter it again in Settings.",
            )
        })?)
    } else {
        None
    };
    Ok(AiConnection {
        provider: settings.provider,
        model: settings.model,
        base_url: settings.base_url,
        key,
    })
}
