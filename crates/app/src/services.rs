//! The parts of JobHelm that other crates provide.
//!
//! Types those crates own pass through as JSON, so this crate does not depend
//! on their shape.

use std::collections::HashMap;

use async_trait::async_trait;
use jobhelm_core::{Posting, Reply};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::secrets::Secret;

/// Why a part could not do its work, as one plain sentence for the user.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ServiceError(pub String);

/// Shorthand for results from the parts.
pub type ServiceResult<T> = Result<T, ServiceError>;

/// What one job board published.
#[derive(Debug, Clone, Default)]
pub struct BoardRead {
    /// The postings. Their `source` is the board's key.
    pub postings: Vec<Posting>,
    /// False when some could not be read.
    pub complete: bool,
}

/// A mailbox, without its password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailAccount {
    /// The address, which is also the name to log in with.
    pub address: String,
    /// The IMAP server.
    pub host: String,
    /// Its TLS port.
    pub port: u16,
}

/// What one mail folder held.
#[derive(Debug, Clone, Default)]
pub struct FolderRead {
    /// The folder's name.
    pub folder: String,
    /// Messages about applications.
    pub replies: Vec<Reply>,
    /// Where to continue next time. Only after a complete read.
    pub checkpoint: Option<Value>,
    /// What went wrong, if anything did.
    pub error: Option<String>,
}

/// A CV that could be read.
#[derive(Debug, Clone)]
pub struct ReadCv {
    /// Its plain text.
    pub text: String,
    /// All that was read, for [`Services::review_cv`].
    pub document: Value,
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

/// Everything JobHelm asks of its other parts.
#[async_trait]
pub trait Services: Send + Sync {
    /// The key of the board behind a link, or `None` when it is not one JobHelm
    /// can read. A board's own key is accepted too.
    fn board_key(&self, link: &str) -> Option<String>;
    /// Reads a board.
    async fn read_board(&self, key: &str, company: Option<&str>) -> ServiceResult<BoardRead>;
    /// The starter list of boards: `CatalogEntry[]`.
    fn catalog(&self) -> ServiceResult<Value>;

    /// The mail server for an address, when it is a well-known one.
    fn guess_mail_host(&self, address: &str) -> Option<String>;
    /// Checks that the mailbox can be opened.
    async fn test_login(&self, account: &MailAccount, password: &Secret) -> ServiceResult<()>;
    /// Reads what is new since the checkpoints, which are kept by folder.
    async fn read_mail(
        &self,
        account: &MailAccount,
        password: &Secret,
        checkpoints: &HashMap<String, Value>,
        companies: &[String],
    ) -> ServiceResult<Vec<FolderRead>>;

    /// Reads a CV file. May block.
    fn read_cv(&self, bytes: &[u8], file_name: &str) -> ServiceResult<ReadCv>;
    /// Checks a CV, against a job when there is one: `CvReview`. May block.
    fn review_cv(&self, document: &Value, job: Option<&str>) -> ServiceResult<Value>;

    /// Suggests better wording: `CvAdvice`.
    async fn improve_cv(&self, ai: &AiConnection, cv: &str, job: &str) -> ServiceResult<Value>;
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
