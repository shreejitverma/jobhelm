//! The real parts, except that the mail server may have any certificate.

use std::collections::HashMap;

use async_trait::async_trait;
use jobhelm_ai::{CvAdvice, SuggestedModel};
use jobhelm_app::{
    live::Live,
    secrets::Secret,
    services::{AiConnection, BoardRules, ServiceError, ServiceResult, Services},
};
use jobhelm_mail::{Account, Checkpoint, FolderRead, MailError, testing};
use jobhelm_sources::{BoardRead, SourceError};

/// Everything live, and mail from a test server such as GreenMail.
pub struct Rehearsal(pub Live);

#[async_trait]
impl Services for Rehearsal {
    fn board_key(&self, link: &str) -> Option<String> {
        self.0.board_key(link)
    }
    fn board_rules(&self, key: &str) -> Option<BoardRules> {
        self.0.board_rules(key)
    }
    async fn read_board(&self, key: &str, company: Option<&str>) -> Result<BoardRead, SourceError> {
        self.0.read_board(key, company).await
    }
    async fn description(
        &self,
        key: &str,
        external_id: &str,
    ) -> Result<Option<String>, SourceError> {
        self.0.description(key, external_id).await
    }
    fn mail_host(&self, address: &str, given: &str) -> ServiceResult<String> {
        self.0.mail_host(address, given)
    }
    async fn test_login(&self, account: &Account, password: &Secret) -> ServiceResult<()> {
        let folders = testing::test_login(account, password.expose()).await;
        folders.map(drop).map_err(ServiceError::from)
    }
    async fn read_mail(
        &self,
        account: &Account,
        password: &Secret,
        checkpoints: &HashMap<String, Checkpoint>,
        companies: &[String],
        unread_since: Option<jiff::civil::Date>,
    ) -> Result<Vec<FolderRead>, MailError> {
        testing::sync(
            account,
            password.expose(),
            checkpoints,
            companies,
            unread_since,
        )
        .await
    }
    fn check_ai(&self, ai: &AiConnection) -> ServiceResult<()> {
        self.0.check_ai(ai)
    }
    fn suggested_models(&self) -> &'static [SuggestedModel] {
        self.0.suggested_models()
    }
    async fn improve_cv(&self, ai: &AiConnection, cv: &str, job: &str) -> ServiceResult<CvAdvice> {
        self.0.improve_cv(ai, cv, job).await
    }
    async fn cover_letter(
        &self,
        ai: &AiConnection,
        cv: &str,
        job: &str,
        notes: &str,
    ) -> ServiceResult<String> {
        self.0.cover_letter(ai, cv, job, notes).await
    }
    async fn answer(
        &self,
        ai: &AiConnection,
        cv: &str,
        job: &str,
        question: &str,
    ) -> ServiceResult<String> {
        self.0.answer(ai, cv, job, question).await
    }
}
