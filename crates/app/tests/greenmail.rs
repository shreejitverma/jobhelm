//! Mail from a real server to an approved change, through the router.
//!
//! `crates/mail/README.md` says how to start GreenMail. Use a fresh container
//! for each run, then:
//!
//! ```sh
//! cargo test -p jobhelm --test greenmail -- --ignored
//! ```

#![allow(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure report"
)]

mod common;

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    sync::Arc,
};

use common::{Desk, application, rehearsal::Rehearsal};
use jobhelm_app::{App, live::Live, server};
use jobhelm_core::Store;
use serde_json::{Value, json};

const ME: &str = "me@example.test";

fn port(name: &str, default: u16) -> u16 {
    std::env::var(name).map_or(default, |port| port.parse().unwrap())
}

fn send_mail(from: &str, subject: &str, body: &str) {
    let smtp = TcpStream::connect(("127.0.0.1", port("GREENMAIL_SMTP", 3025))).unwrap();
    let mut smtp = BufReader::new(smtp);
    for step in [
        String::new(),
        "HELO localhost\r\n".into(),
        format!("MAIL FROM:<{from}>\r\n"),
        format!("RCPT TO:<{ME}>\r\n"),
        "DATA\r\n".into(),
        format!("From: {from}\r\nTo: {ME}\r\nSubject: {subject}\r\n\r\n{body}\r\n.\r\n"),
        "QUIT\r\n".into(),
    ] {
        smtp.get_mut().write_all(step.as_bytes()).unwrap();
        let mut answer = String::new();
        smtp.read_line(&mut answer).unwrap();
        assert!(answer.starts_with(['2', '3']), "{step}: {answer}");
    }
    let _ = smtp.read_to_end(&mut Vec::new());
}

fn subjects(suggestions: &Value) -> Vec<&str> {
    let suggestions = suggestions.as_array().unwrap().iter();
    suggestions
        .map(|each| each["reply"]["subject"].as_str().unwrap())
        .collect()
}

#[tokio::test]
#[ignore = "needs GreenMail; see crates/mail/README.md"]
async fn a_reply_becomes_an_approved_change() {
    let mut desk = Desk::new();
    desk.app = App::new(
        Store::in_memory().unwrap(),
        desk.folder.path().to_owned(),
        Arc::new(Rehearsal(Live::new().unwrap())),
        desk.secrets.clone(),
    );
    desk.router = server::router(desk.app.clone(), |_| None);

    send_mail(
        "jobs@maplewood.example",
        "Maplewood Care: interview invitation",
        "We would like to invite you to an interview on Tuesday.",
    );
    send_mail(
        "hr@initech.example",
        "Initech: your documents",
        "Thank you.",
    );
    send_mail("mum@family.example", "Dinner", "Private.");

    let account = |password: &str| {
        json!({
            "address": ME, "host": "127.0.0.1", "port": port("GREENMAIL_IMAPS", 3993),
            "password": password,
        })
    };
    let wrong = desk.post("/api/mail/accounts", account("wrong")).await;
    assert!(wrong.error().contains("refused to sign in"));
    desk.post("/api/mail/accounts", account("secret")).await;

    let maplewood = application("Maplewood Care", "applied");
    let id = desk.post("/api/applications", maplewood).await.json()["id"].clone();
    let status = desk.post("/api/mail/sync", json!({})).await.json();
    assert_eq!(status["failures"], json!([]));
    let suggestions = desk.get("/api/suggestions").await.json();
    assert_eq!(
        subjects(&suggestions),
        ["Maplewood Care: interview invitation"]
    );
    assert_eq!(suggestions[0]["application_id"], id);
    assert_eq!(suggestions[0]["proposed_stage"], "interview");

    let path = format!("/api/suggestions/{}", suggestions[0]["id"]);
    let approve = json!({ "action": "approve", "application_id": id, "stage": "interview" });
    desk.post(&path, approve).await;
    let applications = desk.get("/api/applications").await.json();
    assert_eq!(applications[0]["stage"], "interview");

    // Mail that came before this company was tracked is found now.
    desk.post("/api/applications", application("Initech", "applied"))
        .await;
    desk.post("/api/mail/sync", json!({})).await;
    let suggestions = desk.get("/api/suggestions").await.json();
    assert_eq!(subjects(&suggestions), ["Initech: your documents"]);
}
