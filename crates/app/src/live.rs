//! The real parts behind [`Services`]. This is the only file that calls them.

use std::collections::HashMap;

use async_trait::async_trait;
use serde_json::Value;

use crate::{
    secrets::Secret,
    services::{
        AiConnection, BoardRead, FolderRead, MailAccount, ReadCv, ServiceError, ServiceResult,
        Services,
    },
};

/// Job boards, mail, CV checks, and AI, as this version provides them.
#[derive(Debug, Clone, Copy, Default)]
pub struct Live;

fn not_connected<T>(what: &str) -> ServiceResult<T> {
    Err(ServiceError(format!(
        "{what} is not connected yet in this version of JobHelm."
    )))
}

#[async_trait]
impl Services for Live {
    // jobhelm_sources::Board::from_url(link).map(|board| board.key()), and when
    // that is None, accept a key such as "greenhouse:acme" from the catalog.
    fn board_key(&self, _link: &str) -> Option<String> {
        None
    }

    // jobhelm_sources::Client::read(&board, company).await, with the board
    // rebuilt from its key. Keep one Client in `Live`, so that its limits per
    // host hold across boards.
    async fn read_board(&self, _key: &str, _company: Option<&str>) -> ServiceResult<BoardRead> {
        not_connected("Reading job boards")
    }

    // serde_json::to_value(jobhelm_sources::catalog())
    fn catalog(&self) -> ServiceResult<Value> {
        not_connected("The list of job boards")
    }

    // jobhelm_mail::guess_host(address).map(str::to_owned)
    fn guess_mail_host(&self, _address: &str) -> Option<String> {
        None
    }

    // jobhelm_mail::test_login(&account, password.expose()).await, ignoring the
    // folder names it returns.
    async fn test_login(&self, _account: &MailAccount, _password: &Secret) -> ServiceResult<()> {
        not_connected("Mail")
    }

    // jobhelm_mail::sync(&account, password.expose(), &checkpoints, &options).await,
    // with the companies in SyncOptions and each Checkpoint to and from JSON.
    async fn read_mail(
        &self,
        _account: &MailAccount,
        _password: &Secret,
        _checkpoints: &HashMap<String, Value>,
        _companies: &[String],
    ) -> ServiceResult<Vec<FolderRead>> {
        not_connected("Mail")
    }

    // jobhelm_cv::read(bytes, file_name), with the CvText as `document`.
    fn read_cv(&self, _bytes: &[u8], _file_name: &str) -> ServiceResult<ReadCv> {
        not_connected("Reading CVs")
    }

    // jobhelm_cv::review(&cv, job), with the CvText from `document`.
    fn review_cv(&self, _document: &Value, _job: Option<&str>) -> ServiceResult<Value> {
        not_connected("Checking CVs")
    }

    // jobhelm_ai::Assistant::improve_cv(cv, job).await
    async fn improve_cv(&self, _ai: &AiConnection, _cv: &str, _job: &str) -> ServiceResult<Value> {
        not_connected("AI help")
    }

    // jobhelm_ai::Assistant::cover_letter(cv, job, notes).await
    async fn cover_letter(
        &self,
        _ai: &AiConnection,
        _cv: &str,
        _job: &str,
        _notes: &str,
    ) -> ServiceResult<String> {
        not_connected("AI help")
    }

    // jobhelm_ai::Assistant::answer(cv, job, question).await
    async fn answer(
        &self,
        _ai: &AiConnection,
        _cv: &str,
        _job: &str,
        _question: &str,
    ) -> ServiceResult<String> {
        not_connected("AI help")
    }
}
