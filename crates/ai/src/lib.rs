//! Optional help from an AI provider the user chose and pays for, or runs at home.
//!
//! An [`Assistant`] improves the wording of a CV, and drafts cover letters and answers.
//! The CV, the posting, and the notes are sent as data, apart from the instructions.
//! What comes back is checked in code: see [`CvAdvice`] and [`check_facts`].
//!
//! Nothing here writes a log. Keys, prompts, and CV text are not part of any error or
//! `Debug` output.

mod advice;
mod anthropic;
mod error;
mod facts;
mod http;
mod openai;
mod prompt;
mod provider;
#[cfg(test)]
mod testing;

pub use advice::{CvAdvice, CvEdit};
pub use error::AiError;
pub use facts::{FactKind, FactWarning, check_facts};
pub use provider::{ApiKey, Provider, SuggestedModel, suggested_models};

use http::Connection;
use prompt::{MAX_DOCUMENT_CHARS, MAX_NOTE_CHARS, Prompt};
use url::Url;

/// A connection to one provider with one model.
pub struct Assistant {
    connection: Connection,
    provider: Provider,
    endpoint: Url,
}

// The key is left out on purpose.
impl std::fmt::Debug for Assistant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Assistant")
            .field("provider", &self.provider)
            .finish_non_exhaustive()
    }
}

impl Assistant {
    /// Prepares a connection. Nothing is sent yet.
    pub fn new(provider: Provider, key: Option<ApiKey>) -> Result<Self, AiError> {
        let endpoint = provider.endpoint()?;
        Self::with_endpoint(provider, key, endpoint)
    }

    fn with_endpoint(
        provider: Provider,
        key: Option<ApiKey>,
        endpoint: Url,
    ) -> Result<Self, AiError> {
        if provider.model().trim().is_empty() {
            return Err(AiError::NoModel);
        }
        let key = key.filter(|key| !key.expose().trim().is_empty());
        if key.is_none() && matches!(provider, Provider::Anthropic { .. }) {
            return Err(AiError::NoKey);
        }
        Ok(Self {
            connection: Connection::new(key, &endpoint)?,
            provider,
            endpoint,
        })
    }

    /// Suggests better wording for a CV, for one job.
    ///
    /// Every suggestion is about text that is really in the CV, and carries a warning for
    /// each name, number, date, skill, or qualification the CV does not have.
    pub async fn improve_cv(&self, cv: &str, job: &str) -> Result<CvAdvice, AiError> {
        need(cv, "CV")?;
        need(job, "job description")?;
        let prompt = prompt::improve_cv(cv, job);
        let reply = self.ask(&prompt).await?;
        advice::read(&reply, cv)
    }

    /// Drafts a cover letter. Facts the CV and notes do not give are left as placeholders in
    /// square brackets.
    pub async fn cover_letter(&self, cv: &str, job: &str, notes: &str) -> Result<String, AiError> {
        need(cv, "CV")?;
        need(job, "job description")?;
        fits(notes, "notes", MAX_NOTE_CHARS)?;
        self.ask(&prompt::cover_letter(cv, job, notes)).await
    }

    /// Drafts an answer to a question on an application form, in the same way.
    pub async fn answer(&self, cv: &str, job: &str, question: &str) -> Result<String, AiError> {
        need(cv, "CV")?;
        fits(job, "job description", MAX_DOCUMENT_CHARS)?;
        need(question, "question")?;
        fits(question, "question", MAX_NOTE_CHARS)?;
        self.ask(&prompt::answer(cv, job, question)).await
    }

    async fn ask(&self, prompt: &Prompt) -> Result<String, AiError> {
        let reply = match &self.provider {
            Provider::Anthropic { model } => {
                anthropic::ask(&self.connection, &self.endpoint, model, prompt).await?
            }
            Provider::OpenAiCompatible { model, .. } => {
                openai::ask(&self.connection, &self.endpoint, model, prompt).await?
            }
        };
        let reply = reply.trim();
        if reply.is_empty() {
            return Err(AiError::BadReply);
        }
        Ok(reply.to_owned())
    }
}

/// Text is never cut to fit: an answer about half a CV would mislead.
fn fits(text: &str, what: &'static str, limit: usize) -> Result<(), AiError> {
    if text.chars().count() > limit {
        return Err(AiError::InputTooLong { what });
    }
    Ok(())
}

fn need(text: &str, what: &'static str) -> Result<(), AiError> {
    if text.trim().is_empty() {
        return Err(AiError::Missing { what });
    }
    fits(text, what, MAX_DOCUMENT_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn shared<T: Send + Sync>() {}

    #[test]
    fn an_assistant_can_be_shared_and_never_shows_its_key() {
        shared::<Assistant>();
        let key = ApiKey::new("sk-secret-123");
        assert_eq!(format!("{key:?}"), "ApiKey(hidden)");
        let assistant = Assistant::new(
            Provider::Anthropic {
                model: "claude-opus-5-6".to_owned(),
            },
            Some(key),
        )
        .unwrap();
        let shown = format!("{assistant:?} {assistant:#?}");
        assert!(
            shown.contains("claude-opus-5-6") && !shown.contains("secret"),
            "{shown}"
        );
    }

    #[test]
    fn a_missing_key_or_model_is_said_before_anything_is_sent() {
        let anthropic = |model: &str| Provider::Anthropic {
            model: model.to_owned(),
        };
        let new = |provider, key: Option<&str>| {
            Assistant::new(provider, key.map(ApiKey::new)).map(|_| ())
        };
        assert_eq!(new(anthropic("m"), None), Err(AiError::NoKey));
        assert_eq!(new(anthropic("m"), Some(" ")), Err(AiError::NoKey));
        assert_eq!(new(anthropic(" "), Some("k")), Err(AiError::NoModel));
        let broken = new(anthropic("m"), Some("line\nbreak"));
        assert_eq!(broken, Err(AiError::BadKey));
    }

    #[tokio::test]
    async fn empty_and_oversized_input_is_refused() {
        let assistant = Assistant::new(
            Provider::OpenAiCompatible {
                base_url: "http://127.0.0.1:9".to_owned(),
                model: "m".to_owned(),
            },
            None,
        )
        .unwrap();
        assert_eq!(
            assistant.improve_cv(" ", "job").await,
            Err(AiError::Missing { what: "CV" })
        );
        assert_eq!(
            assistant.answer("cv", "", "").await,
            Err(AiError::Missing { what: "question" })
        );
        let long = "x".repeat(MAX_DOCUMENT_CHARS + 1);
        assert_eq!(
            assistant.cover_letter("cv", &long, "").await,
            Err(AiError::InputTooLong {
                what: "job description"
            })
        );
    }
}
