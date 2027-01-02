//! What JobHelm asks of job boards, mail servers, and AI providers.
//!
//! All of it reaches beyond this computer, so tests put a pretend version in its
//! place. Checking a CV does not, and is called where it is needed.

use std::{collections::HashMap, time::Duration};

use async_trait::async_trait;
use jobhelm_ai::{CvAdvice, SuggestedModel};
use jobhelm_mail::{Account, Checkpoint, FolderRead, MailError};
use jobhelm_sources::{BoardRead, SourceError};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::secrets::Secret;

/// Why a part could not do its work, as one plain sentence for the user.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ServiceError(pub String);

/// Shorthand for results from the parts.
pub type ServiceResult<T> = Result<T, ServiceError>;

/// What kind of board one is, and how it may be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardRules {
    /// The service's name, to show as the source of its jobs.
    pub service: &'static str,
    /// It lists recent jobs only, so its reads are never complete.
    pub is_feed: bool,
    /// The shortest time to leave between two reads.
    pub min_interval: Duration,
}

/// The kinds of AI provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum AiProvider {
    /// Anthropic's own service.
    Anthropic,
    /// Anything that speaks the `OpenAI` chat protocol, such as Ollama.
    OpenAiCompatible,
}

/// Everything needed to ask an AI provider something.
#[derive(Debug, Clone)]
pub struct AiConnection {
    /// The kind of provider.
    pub provider: AiProvider,
    /// The model's name.
    pub model: String,
    /// Where it runs. Always there for [`AiProvider::OpenAiCompatible`].
    pub base_url: Option<String>,
    /// The key, when it needs one.
    pub key: Option<Secret>,
}

/// Everything JobHelm asks of the world outside.
#[async_trait]
pub trait Services: Send + Sync {
    /// The key of the board behind a link, or `None` when it is not one JobHelm
    /// can read. A board's own key is accepted too.
    fn board_key(&self, link: &str) -> Option<String>;
    /// What to know about a board. `None` when this version cannot read it.
    fn board_rules(&self, key: &str) -> Option<BoardRules>;
    /// Reads a board.
    async fn read_board(&self, key: &str, company: Option<&str>) -> Result<BoardRead, SourceError>;
    /// Fetches one job's description, for boards whose list leaves it out.
    async fn description(
        &self,
        key: &str,
        external_id: &str,
    ) -> Result<Option<String>, SourceError>;

    /// The mail server for an address: the one given, or a well-known one when
    /// that is empty. Refuses a server that is not the address's own provider's.
    fn mail_host(&self, address: &str, given: &str) -> ServiceResult<String>;
    /// Checks that the mailbox can be opened.
    async fn test_login(&self, account: &Account, password: &Secret) -> ServiceResult<()>;
    /// Reads what is new since the checkpoints, which are kept by folder. The
    /// first read goes back to `unread_since`, or further.
    async fn read_mail(
        &self,
        account: &Account,
        password: &Secret,
        checkpoints: &HashMap<String, Checkpoint>,
        companies: &[String],
        unread_since: Option<jiff::civil::Date>,
    ) -> Result<Vec<FolderRead>, MailError>;

    /// Checks that a connection makes sense. Nothing is sent.
    fn check_ai(&self, ai: &AiConnection) -> ServiceResult<()>;
    /// Models to offer.
    fn suggested_models(&self) -> &'static [SuggestedModel];
    /// Suggests better wording.
    async fn improve_cv(&self, ai: &AiConnection, cv: &str, job: &str) -> ServiceResult<CvAdvice>;
    /// Drafts a cover letter.
    async fn cover_letter(
        &self,
        ai: &AiConnection,
        cv: &str,
        job: &str,
        notes: &str,
    ) -> ServiceResult<String>;
    /// Drafts an answer to a question on an application form.
    async fn answer(
        &self,
        ai: &AiConnection,
        cv: &str,
        job: &str,
        question: &str,
    ) -> ServiceResult<String>;
}
