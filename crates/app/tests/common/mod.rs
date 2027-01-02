//! A JobHelm with pretend boards, mail, CV checks, AI, and password store.

#![allow(
    clippy::unwrap_used,
    dead_code,
    reason = "a panic in a test helper is the failure report, and no test file uses all of it"
)]

pub mod rehearsal;

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use jobhelm_ai::{CvAdvice, CvEdit, SuggestedModel};
use jobhelm_app::{
    App,
    live::Live,
    secrets::{Secret, Secrets, SecretsError},
    server,
    services::{AiConnection, BoardRules, ServiceError, ServiceResult, Services},
};
use jobhelm_core::{Posting, Reply, Signal, Store};
use jobhelm_mail::{Account, Checkpoint, FolderRead, MailError};
use jobhelm_sources::{BoardRead, SourceError};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tower::ServiceExt;

pub const PASSWORD: &str = "correct horse battery";
pub const KEY: &str = "key-1234567890";

/// A password store that lives as long as the test.
#[derive(Default)]
pub struct FakeSecrets {
    pub kept: Mutex<HashMap<String, String>>,
    pub broken: Mutex<bool>,
    /// Entries can be saved, and not be removed.
    pub stuck: Mutex<bool>,
}

impl FakeSecrets {
    fn check(&self) -> Result<(), SecretsError> {
        if *self.broken.lock().unwrap() {
            return Err(SecretsError("it is locked".into()));
        }
        Ok(())
    }
}

impl FakeSecrets {
    /// The only secret whose name starts like this. Names hold the destination.
    pub fn only(&self, start: &str) -> Option<String> {
        let kept = self.kept.lock().unwrap();
        let mut found = kept.iter().filter(|(name, _)| name.starts_with(start));
        let only = found.next().map(|(_, secret)| secret.clone());
        assert!(found.next().is_none(), "an old entry stayed behind");
        only
    }
}

impl Secrets for FakeSecrets {
    fn get(&self, name: &str) -> Result<Option<Secret>, SecretsError> {
        self.check()?;
        Ok(self.kept.lock().unwrap().get(name).map(Secret::new))
    }
    fn set(&self, name: &str, secret: &Secret) -> Result<(), SecretsError> {
        self.check()?;
        let text = secret.expose().to_owned();
        self.kept.lock().unwrap().insert(name.to_owned(), text);
        Ok(())
    }
    fn delete(&self, name: &str) -> Result<(), SecretsError> {
        self.check()?;
        if *self.stuck.lock().unwrap() {
            return Err(SecretsError("it said no".into()));
        }
        self.kept.lock().unwrap().remove(name);
        Ok(())
    }
}

/// What a mail read was asked.
pub struct MailRead {
    pub checkpoints: HashMap<String, Checkpoint>,
    pub companies: Vec<String>,
    pub unread_since: Option<jiff::civil::Date>,
    pub password: String,
}

/// Parts that answer what the test told them to.
pub struct FakeServices {
    /// What each board answers. A board that is not here crashes.
    pub boards: Mutex<HashMap<String, Result<BoardRead, SourceError>>>,
    /// What each job's description answers, by its id on the board.
    pub descriptions: Mutex<HashMap<String, Result<Option<String>, SourceError>>>,
    /// The boards that were read, in order.
    pub board_reads: Mutex<Vec<String>>,
    /// The shortest time between two reads of a board.
    pub min_interval: Mutex<Duration>,
    /// Permits to read a board, for tests that look at a refresh in progress.
    pub gate: Semaphore,
    /// Permits to read mail, for tests that look at a check in progress.
    pub mail_gate: Semaphore,
    /// What reading mail answers.
    pub mail: Mutex<Result<Vec<FolderRead>, MailError>>,
    /// What each mail read was asked.
    pub mail_reads: Mutex<Vec<MailRead>>,
    /// What was sent to the AI provider, and with which connection.
    pub asked: Mutex<Vec<(AiConnection, Vec<String>)>>,
}

impl Default for FakeServices {
    fn default() -> Self {
        Self {
            boards: Mutex::default(),
            descriptions: Mutex::default(),
            board_reads: Mutex::default(),
            min_interval: Mutex::default(),
            gate: Semaphore::new(Semaphore::MAX_PERMITS),
            mail_gate: Semaphore::new(Semaphore::MAX_PERMITS),
            mail: Mutex::new(Ok(Vec::new())),
            mail_reads: Mutex::default(),
            asked: Mutex::default(),
        }
    }
}

impl FakeServices {
    fn ask(&self, ai: &AiConnection, texts: &[&str]) {
        let texts = texts.iter().map(|text| (*text).to_owned()).collect();
        self.asked.lock().unwrap().push((ai.clone(), texts));
    }
}

#[async_trait]
impl Services for FakeServices {
    fn board_key(&self, link: &str) -> Option<String> {
        link.strip_prefix("https://boards.example/")
            .map(|rest| format!("greenhouse:{}", rest.split(['/', '?']).next().unwrap()))
            .or_else(|| {
                link.starts_with("https://remotive.com/")
                    .then(|| "remotive".to_owned())
            })
            .or_else(|| {
                let is_key = link.starts_with("greenhouse:") || link == "remotive";
                is_key.then(|| link.to_owned())
            })
    }
    fn board_rules(&self, key: &str) -> Option<BoardRules> {
        let is_feed = key == "remotive";
        Some(BoardRules {
            service: if is_feed { "Remotive" } else { "Greenhouse" },
            is_feed,
            min_interval: *self.min_interval.lock().unwrap(),
        })
    }
    async fn read_board(
        &self,
        key: &str,
        _company: Option<&str>,
    ) -> Result<BoardRead, SourceError> {
        self.board_reads.lock().unwrap().push(key.to_owned());
        self.gate.acquire().await.unwrap().forget();
        let answer = self.boards.lock().unwrap().get(key).cloned();
        answer.unwrap()
    }
    async fn description(
        &self,
        _key: &str,
        external_id: &str,
    ) -> Result<Option<String>, SourceError> {
        let answers = self.descriptions.lock().unwrap();
        answers.get(external_id).cloned().unwrap_or(Ok(None))
    }
    fn mail_host(&self, address: &str, given: &str) -> ServiceResult<String> {
        if address.ends_with("@mail.example") && given.is_empty() {
            return Ok("imap.mail.example".to_owned());
        }
        // Choosing sends nothing, so the real one does it here too.
        Live::new()?.mail_host(address, given)
    }
    async fn test_login(&self, _account: &Account, password: &Secret) -> ServiceResult<()> {
        if password.expose() == PASSWORD {
            Ok(())
        } else {
            Err(ServiceError("The mail server refused the password.".into()))
        }
    }
    async fn read_mail(
        &self,
        _account: &Account,
        password: &Secret,
        checkpoints: &HashMap<String, Checkpoint>,
        companies: &[String],
        unread_since: Option<jiff::civil::Date>,
    ) -> Result<Vec<FolderRead>, MailError> {
        self.mail_reads.lock().unwrap().push(MailRead {
            checkpoints: checkpoints.clone(),
            companies: companies.to_vec(),
            unread_since,
            password: password.expose().to_owned(),
        });
        self.mail_gate.acquire().await.unwrap().forget();
        self.mail.lock().unwrap().clone()
    }
    fn check_ai(&self, ai: &AiConnection) -> ServiceResult<()> {
        // Checking sends nothing, so the real one does it here too.
        Live::new()?.check_ai(ai)
    }
    fn suggested_models(&self) -> &'static [SuggestedModel] {
        jobhelm_ai::suggested_models()
    }
    async fn improve_cv(&self, ai: &AiConnection, cv: &str, job: &str) -> ServiceResult<CvAdvice> {
        self.ask(ai, &[cv, job]);
        Ok(CvAdvice {
            summary: "A good start.".into(),
            edits: vec![CvEdit {
                original: "Nurse".into(),
                suggested: "Ward nurse".into(),
                reason: "It is clearer.".into(),
                warnings: Vec::new(),
            }],
            gaps: Vec::new(),
            left_out: 0,
        })
    }
    async fn cover_letter(
        &self,
        ai: &AiConnection,
        cv: &str,
        job: &str,
        notes: &str,
    ) -> ServiceResult<String> {
        self.ask(ai, &[cv, job, notes]);
        Ok("Dear Acme, I managed 12 wards.".into())
    }
    async fn answer(
        &self,
        ai: &AiConnection,
        _cv: &str,
        _job: &str,
        _question: &str,
    ) -> ServiceResult<String> {
        self.ask(ai, &[]);
        Err(ServiceError(
            "The AI provider is busy. Try again later.".into(),
        ))
    }
}

/// What came back.
pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
    pub fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }
    pub fn header(&self, name: header::HeaderName) -> &str {
        self.headers[name].to_str().unwrap()
    }
    /// The plain sentence of a failure.
    pub fn error(&self) -> String {
        let body = self.json();
        assert_eq!(body.as_object().unwrap().len(), 1);
        body["error"].as_str().unwrap().to_owned()
    }
}

/// A JobHelm to send requests to.
pub struct Desk {
    pub app: App,
    pub router: Router,
    pub services: Arc<FakeServices>,
    pub secrets: Arc<FakeSecrets>,
    /// The data folder.
    pub folder: tempfile::TempDir,
}

fn web_app(path: &str) -> Option<Cow<'static, [u8]>> {
    match path {
        "index.html" => Some(Cow::Borrowed(b"<title>The app</title>")),
        "assets/app-1a2b.js" => Some(Cow::Borrowed(b"start()")),
        _ => None,
    }
}

impl Desk {
    pub fn new() -> Self {
        let services = Arc::new(FakeServices::default());
        let secrets = Arc::new(FakeSecrets::default());
        let folder = tempfile::tempdir().unwrap();
        let app = App::new(
            Store::open(&folder.path().join("jobhelm.db")).unwrap(),
            folder.path().to_owned(),
            services.clone(),
            secrets.clone(),
        );
        Self {
            router: server::router(app.clone(), web_app),
            app,
            services,
            secrets,
            folder,
        }
    }

    pub async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.router.clone().oneshot(request).await.unwrap();
        Answer {
            status: response.status(),
            headers: response.headers().clone(),
            body: response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .to_vec(),
        }
    }

    pub async fn get(&self, path: &str) -> Answer {
        self.send(
            Request::get(path)
                .header(header::HOST, "127.0.0.1:4627")
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    /// Sends a change the way JobHelm's own page does.
    pub async fn change(&self, method: Method, path: &str, body: &Value) -> Answer {
        self.send(
            change(method, path)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    pub async fn post(&self, path: &str, body: Value) -> Answer {
        self.change(Method::POST, path, &body).await
    }

    pub async fn put(&self, path: &str, body: Value) -> Answer {
        self.change(Method::PUT, path, &body).await
    }

    pub async fn delete(&self, path: &str) -> Answer {
        self.send(change(Method::DELETE, path).body(Body::empty()).unwrap())
            .await
    }

    /// Adds a CV the way a browser sends a file.
    pub async fn upload(&self, file_name: &str, content: &[u8]) -> Answer {
        self.upload_to(Method::POST, "/api/cvs", file_name, content)
            .await
    }

    pub async fn upload_to(
        &self,
        method: Method,
        path: &str,
        file_name: &str,
        content: &[u8],
    ) -> Answer {
        let mut body = format!(
            "--edge\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\nhello\r\n\
             --edge\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .into_bytes();
        body.extend(content);
        body.extend(b"\r\n--edge--\r\n");
        self.send(
            change(method, path)
                .header(header::CONTENT_TYPE, "multipart/form-data; boundary=edge")
                .body(Body::from(body))
                .unwrap(),
        )
        .await
    }

    /// Decides what a board answers from now on.
    pub fn board(&self, key: &str, answer: Result<BoardRead, SourceError>) {
        let mut boards = self.services.boards.lock().unwrap();
        boards.insert(key.to_owned(), answer);
    }

    /// Everything in the database, as text.
    pub async fn settings(&self) -> String {
        let all = self
            .app
            .with_store(|store| store.list::<Value>(""))
            .await
            .unwrap();
        format!("{all:?}")
    }
}

/// A request that carries what JobHelm's own page sends with a change.
pub fn change(method: Method, path: &str) -> axum::http::request::Builder {
    Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "127.0.0.1:4627")
        .header(header::ORIGIN, "http://127.0.0.1:4627")
        .header("X-JobHelm", "1")
}

pub fn posting(id: &str, title: &str) -> Posting {
    Posting {
        source: "greenhouse:acme".into(),
        external_id: id.into(),
        company: "Acme".into(),
        title: title.into(),
        url: format!("https://boards.example/acme/{id}"),
        location: "Leeds".into(),
        workplace: None,
        level: None,
        posted_on: None,
        description: format!("Work as a {title}."),
        pay: None,
    }
}

/// A CV with what the checks look for, and "nurse" in it.
pub const CV: &str = "Sam Ruiz\nsam@mail.example\n\nExperience\nNurse, Maplewood Care\n2021 - 2024\n\
    - Cared for patients on night shifts\n\nSkills\nTriage, phlebotomy\n";

pub fn board_read(postings: &[Posting], complete: bool) -> BoardRead {
    BoardRead {
        postings: postings.to_vec(),
        complete,
        problem: None,
    }
}

/// What a board answers when it is not working.
pub fn board_failed() -> SourceError {
    SourceError::Status {
        host: "boards.example".into(),
        status: 500,
        retry_after: None,
    }
}

/// How [`board_failed`] is shown.
pub const BOARD_FAILED: &str = "boards.example answered with error 500.";

pub fn failed<T>(message: &str) -> ServiceResult<T> {
    Err(ServiceError(message.into()))
}

pub fn application(company: &str, stage: &str) -> Value {
    json!({
        "job_id": null, "company": company, "role": "Nurse", "url": "", "stage": stage,
        "applied_on": null, "next_action": "", "next_action_on": null, "notes": "",
        "found_through": null, "worked_there_before": false, "cv_id": null,
    })
}

pub fn reply(id: &str, signal: Signal) -> Reply {
    Reply {
        message_id: id.into(),
        account: "sam@mail.example".into(),
        from_name: "Acme".into(),
        from_address: "jobs@acme.example".into(),
        subject: "Your application".into(),
        snippet: "Hello Sam".into(),
        received_at: "2026-06-10T12:00:00Z".parse().unwrap(),
        signal,
    }
}
