//! The real job boards, mail servers, and AI providers behind [`Services`].

use std::collections::HashMap;

use async_trait::async_trait;
use jobhelm_ai::{AiError, ApiKey, Assistant, CvAdvice, Provider, SuggestedModel};
use jobhelm_mail::{Account, Checkpoint, FolderRead, MailError};
use jobhelm_sources::{Board, BoardRead, Client, SourceError};

use crate::{
    secrets::Secret,
    services::{AiConnection, AiProvider, BoardRules, ServiceError, ServiceResult, Services},
};

/// The world outside, as it is.
#[derive(Debug, Clone)]
pub struct Live {
    /// One for the whole program, so that its limits per host cover every read.
    boards: Client,
}

impl Live {
    /// Prepares the connections. Nothing is sent yet.
    pub fn new() -> ServiceResult<Self> {
        Ok(Self {
            boards: Client::new()?,
        })
    }
}

impl From<SourceError> for ServiceError {
    fn from(error: SourceError) -> Self {
        Self(sentence(&error.to_string()))
    }
}

impl From<MailError> for ServiceError {
    fn from(error: MailError) -> Self {
        Self(sentence(&error.to_string()))
    }
}

impl From<AiError> for ServiceError {
    fn from(error: AiError) -> Self {
        Self(error.to_string())
    }
}

/// The libraries write errors to stand in the middle of a sentence. Here they
/// stand alone. The name of a server at the start stays as it is.
pub(crate) fn sentence(text: &str) -> String {
    let text = text.trim();
    let first_word = text.split_whitespace().next().unwrap_or_default();
    let is_server = first_word.trim_end_matches('.').contains('.');
    let mut letters = text.chars();
    let first = letters.next().into_iter();
    let mut sentence: String = if is_server {
        text.to_owned()
    } else {
        first.flat_map(char::to_uppercase).chain(letters).collect()
    };
    if !sentence.ends_with(['.', '!', '?']) {
        sentence.push('.');
    }
    sentence
}

fn board(key: &str) -> Result<Board, SourceError> {
    Board::from_key(key).ok_or_else(|| SourceError::NotFound { board: key.into() })
}

fn assistant(ai: &AiConnection) -> ServiceResult<Assistant> {
    let model = ai.model.clone();
    let provider = match ai.provider {
        AiProvider::Anthropic => Provider::Anthropic { model },
        AiProvider::OpenAiCompatible => Provider::OpenAiCompatible {
            base_url: ai.base_url.clone().unwrap_or_default(),
            model,
        },
    };
    let key = ai.key.as_ref().map(|key| ApiKey::new(key.expose()));
    Ok(Assistant::new(provider, key)?)
}

#[async_trait]
impl Services for Live {
    fn board_key(&self, link: &str) -> Option<String> {
        Board::from_url(link).map(|board| board.key())
    }

    fn board_rules(&self, key: &str) -> Option<BoardRules> {
        Board::from_key(key).map(|board| BoardRules {
            service: board.service(),
            is_feed: board.is_feed(),
            min_interval: board.min_interval(),
        })
    }

    async fn read_board(&self, key: &str, company: Option<&str>) -> Result<BoardRead, SourceError> {
        self.boards.read(&board(key)?, company).await
    }

    async fn description(
        &self,
        key: &str,
        external_id: &str,
    ) -> Result<Option<String>, SourceError> {
        self.boards.description(&board(key)?, external_id).await
    }

    fn mail_host(&self, address: &str, given: &str) -> ServiceResult<String> {
        jobhelm_mail::choose_host(address, given).map_err(|error| ServiceError(error.to_string()))
    }

    async fn test_login(&self, account: &Account, password: &Secret) -> ServiceResult<()> {
        jobhelm_mail::test_login(account, password.expose()).await?;
        Ok(())
    }

    async fn read_mail(
        &self,
        account: &Account,
        password: &Secret,
        checkpoints: &HashMap<String, Checkpoint>,
        companies: &[String],
        unread_since: Option<jiff::civil::Date>,
    ) -> Result<Vec<FolderRead>, MailError> {
        jobhelm_mail::sync(
            account,
            password.expose(),
            checkpoints,
            companies,
            unread_since,
        )
        .await
    }

    fn check_ai(&self, ai: &AiConnection) -> ServiceResult<()> {
        assistant(ai).map(drop)
    }

    fn suggested_models(&self) -> &'static [SuggestedModel] {
        jobhelm_ai::suggested_models()
    }

    async fn improve_cv(&self, ai: &AiConnection, cv: &str, job: &str) -> ServiceResult<CvAdvice> {
        Ok(assistant(ai)?.improve_cv(cv, job).await?)
    }

    async fn cover_letter(
        &self,
        ai: &AiConnection,
        cv: &str,
        job: &str,
        notes: &str,
    ) -> ServiceResult<String> {
        Ok(assistant(ai)?.cover_letter(cv, job, notes).await?)
    }

    async fn answer(
        &self,
        ai: &AiConnection,
        cv: &str,
        job: &str,
        question: &str,
    ) -> ServiceResult<String> {
        Ok(assistant(ai)?.answer(cv, job, question).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_off_ai_answer_says_what_helps() {
        let said = ServiceError::from(AiError::MaybeIncomplete).0;
        assert!(said.contains("may be incomplete"), "{said}");
        assert!(said.contains("Turn off thinking"), "{said}");
    }

    #[test]
    fn errors_become_sentences() {
        for (text, expected) in [
            ("could not reach x.example", "Could not reach x.example."),
            ("\"a b\" is not valid", "\"a b\" is not valid."),
            ("Add a key.", "Add a key."),
            ("www.x.example is busy", "www.x.example is busy."),
            ("\u{e9}t\u{e9}", "\u{c9}t\u{e9}."),
        ] {
            assert_eq!(sentence(text), expected);
        }
    }

    #[test]
    fn every_board_on_the_starter_list_can_be_followed() {
        let live = Live::new().unwrap();
        for entry in jobhelm_sources::catalog() {
            let key = entry.board.key();
            assert_eq!(live.board_key(&key).as_ref(), Some(&key));
            assert!(live.board_rules(&key).is_some(), "{key}");
        }
        let feed = live.board_rules("remotive").unwrap();
        assert_eq!((feed.service, feed.is_feed), ("Remotive", true));
        assert_eq!(live.board_key("https://news.example"), None);
    }

    #[test]
    fn an_ai_address_is_checked_before_anything_is_sent() {
        let live = Live::new().unwrap();
        let check = |provider, url: &str, key: Option<&str>| {
            live.check_ai(&AiConnection {
                provider,
                model: "m".into(),
                base_url: Some(url.into()),
                key: key.map(Secret::new),
            })
        };
        let local = AiProvider::OpenAiCompatible;
        assert_eq!(check(local, "http://localhost:11434/v1", None), Ok(()));
        assert_eq!(check(local, "https://ai.example/v1", None), Ok(()));
        assert_eq!(check(AiProvider::Anthropic, "", Some("k")), Ok(()));
        assert!(check(AiProvider::Anthropic, "", None).is_err());
        for bad in [
            "",
            "ai.example",
            "ftp://ai.example",
            "http://ai.example/v1",
            "http://localhost.evil.example",
            "http://localhost@evil.example",
        ] {
            assert!(check(local, bad, None).is_err(), "{bad}");
        }
    }
}
