//! What each route does, through the router.

#![allow(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure report"
)]

mod common;

use std::time::Duration;

use axum::http::{StatusCode, header};
use common::{Desk, KEY, MailRead, PASSWORD, application, board_read, failed, posting, reply};
use jiff::Timestamp;
use jobhelm_app::{App, server, services::FolderRead};
use jobhelm_core::{Level, Posting, Signal, Workplace};
use serde_json::{Value, json};
use tokio::sync::Semaphore;

fn names(list: &Value, field: &str) -> Vec<String> {
    let list = list.as_array().unwrap().iter();
    list.map(|item| item[field].as_str().unwrap().to_owned())
        .collect()
}

/// Waits for a refresh in the background to end, and returns how it went.
async fn finished(desk: &Desk) -> Value {
    for _ in 0..500 {
        let status = desk.get("/api/refresh").await.json();
        if status["running"] == false {
            return status;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the refresh never ended");
}

// The web app

#[tokio::test]
async fn the_web_app_is_served_with_its_page_at_every_address() {
    let desk = Desk::new();
    for path in ["/", "/jobs", "/pipeline/3", "/index.html"] {
        let answer = desk.get(path).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}");
        assert_eq!(answer.text(), "<title>The app</title>");
        assert!(answer.header(header::CONTENT_TYPE).starts_with("text/html"));
        assert_eq!(answer.header(header::CACHE_CONTROL), "no-cache");
    }
    let script = desk.get("/assets/app-1a2b.js").await;
    assert!(script.header(header::CONTENT_TYPE).contains("javascript"));
    assert!(script.header(header::CACHE_CONTROL).contains("immutable"));
    let missing = desk.get("/assets/old.js").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_build_without_the_web_app_says_so() {
    let mut desk = Desk::new();
    desk.router = server::router(desk.app.clone(), |_| None);
    let answer = desk.get("/").await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(answer.text().contains("The web app is not in this build"));
}

#[tokio::test]
async fn health_says_this_is_jobhelm() {
    let answer = Desk::new().get("/api/health").await.json();
    assert_eq!(answer["app"], "jobhelm");
}

// Jobs and boards

#[tokio::test]
async fn jobs_can_be_filtered_and_hidden() {
    let desk = Desk::new();
    let postings = [
        Posting {
            level: Some(Level::Senior),
            workplace: Some(Workplace::OnSite),
            ..posting("1", "Nurse")
        },
        Posting {
            level: Some(Level::Entry),
            workplace: Some(Workplace::Remote),
            ..posting("2", "Cook")
        },
        posting("3", "Baker & Café"),
    ];
    desk.app
        .with_store(move |store| {
            store.record_board("greenhouse:acme", &postings, true, Timestamp::now())
        })
        .await
        .unwrap();

    for (query, expected) in [
        ("", vec!["Baker & Café", "Cook", "Nurse"]),
        ("?text=caf%C3%A9+%26", vec!["Baker & Café"]),
        ("?levels=senior,entry", vec!["Cook", "Nurse"]),
        ("?levels=senior&levels=entry", vec!["Cook", "Nurse"]),
        ("?levels=senior,entry&workplaces=on_site", vec!["Nurse"]),
        (
            "?posted_within_days=1&include_closed=true&include_hidden=0",
            vec!["Baker & Café", "Cook", "Nurse"],
        ),
        (
            "?text=&levels=&posted_within_days=",
            vec!["Baker & Café", "Cook", "Nurse"],
        ),
        ("?limit=1&offset=1", vec!["Cook"]),
    ] {
        let page = desk.get(&format!("/api/jobs{query}")).await.json();
        assert_eq!(names(&page["items"], "title"), expected, "{query}");
    }
    assert_eq!(desk.get("/api/jobs?limit=1").await.json()["total"], 3);

    for query in [
        "levels=boss",
        "limit=-1",
        "include_closed=maybe",
        "colour=red",
    ] {
        let answer = desk.get(&format!("/api/jobs?{query}")).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{query}");
        assert!(answer.error().contains("filter"));
    }

    let cook = desk.get("/api/jobs?text=cook").await.json()["items"][0]["id"].clone();
    let path = format!("/api/jobs/{cook}/hidden");
    let hidden = desk.post(&path, json!({ "hidden": true })).await;
    assert_eq!(hidden.status, StatusCode::NO_CONTENT);
    assert_eq!(hidden.body, b"");
    assert_eq!(desk.get("/api/jobs?text=cook").await.json()["total"], 0);
    let missing = desk
        .post("/api/jobs/99/hidden", json!({ "hidden": true }))
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn adding_a_board_reads_it_and_removing_it_closes_its_jobs() {
    let desk = Desk::new();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    let new = json!({ "url": " https://boards.example/acme/jobs " });
    let added = desk.post("/api/boards", new).await;
    assert_eq!(added.status, StatusCode::OK);
    let board = added.json();
    assert_eq!(board["key"], "greenhouse:acme");
    assert_eq!(board["company"], "Acme");
    assert_eq!(board["open_jobs"], 1);
    assert_eq!(board["error"], json!(null));
    assert!(board["last_read"].is_string());

    let renamed = json!({ "url": "greenhouse:acme", "company": "Acme Care" });
    desk.post("/api/boards", renamed).await;
    let boards = desk.get("/api/boards").await.json();
    assert_eq!(names(&boards, "company"), ["Acme Care"]);

    let removed = desk.delete("/api/boards/greenhouse%3Aacme").await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert_eq!(desk.get("/api/boards").await.json(), json!([]));
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 0);
    let again = desk.delete("/api/boards/greenhouse:acme").await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_link_that_is_no_board_is_refused() {
    let desk = Desk::new();
    let answer = desk
        .post("/api/boards", json!({ "url": "https://news.example" }))
        .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert_eq!(desk.get("/api/boards").await.json(), json!([]));
}

#[tokio::test]
async fn a_failed_read_is_shown_and_loses_nothing() {
    let desk = Desk::new();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    let new = json!({ "url": "greenhouse:acme" });
    let first = desk.post("/api/boards", new).await.json();

    desk.board(
        "greenhouse:acme",
        failed("Acme's job board did not answer."),
    );
    desk.post("/api/refresh", json!({})).await;
    let status = finished(&desk).await;
    assert_eq!(
        status["failures"][0]["error"],
        "Acme's job board did not answer."
    );
    assert_eq!(status["failures"][0]["company"], "Acme");
    let board = desk.get("/api/boards").await.json()[0].clone();
    assert_eq!(board["error"], "Acme's job board did not answer.");
    assert_eq!(board["last_read"], first["last_read"]);
    assert_eq!(board["open_jobs"], 1);

    desk.board("greenhouse:acme", Ok(board_read(&[], false)));
    desk.post("/api/refresh", json!({})).await;
    let status = finished(&desk).await;
    let error = status["failures"][0]["error"].as_str().unwrap();
    assert!(error.contains("Only part"));
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 1);

    desk.board("greenhouse:acme", Ok(board_read(&[], true)));
    desk.post("/api/refresh", json!({})).await;
    assert_eq!(finished(&desk).await["failures"], json!([]));
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 0);
}

#[tokio::test]
async fn a_refresh_runs_once_shows_progress_and_survives_a_crash() {
    let desk = Desk::new();
    let globex = Posting {
        source: "greenhouse:globex".into(),
        company: "Globex".into(),
        ..posting("9", "Cook")
    };
    desk.board("greenhouse:acme", Ok(board_read(&[], true)));
    desk.board("greenhouse:crash", Ok(board_read(&[], true)));
    desk.board("greenhouse:globex", Ok(board_read(&[], true)));
    for key in ["acme", "crash", "globex"] {
        let url = format!("greenhouse:{key}");
        desk.post("/api/boards", json!({ "url": url })).await;
    }
    desk.board("greenhouse:globex", Ok(board_read(&[globex], true)));
    desk.services
        .boards
        .lock()
        .unwrap()
        .remove("greenhouse:crash");

    let gate: &Semaphore = &desk.services.gate;
    let permits = gate.available_permits();
    gate.forget_permits(permits);
    let started = desk.post("/api/refresh", json!({})).await;
    assert_eq!(started.status, StatusCode::ACCEPTED);
    let again = desk.post("/api/refresh", json!({})).await;
    assert_eq!(again.status, StatusCode::ACCEPTED);
    let status = desk.get("/api/refresh").await.json();
    assert_eq!(
        (&status["running"], &status["done"], &status["total"]),
        (&json!(true), &json!(0), &json!(3))
    );

    // Exactly one permit per board: a second refresh would need more.
    gate.add_permits(3);
    let status = finished(&desk).await;
    assert_eq!((&status["done"], &status["added"]), (&json!(3), &json!(1)));
    assert_eq!(names(&status["failures"], "key"), ["greenhouse:crash"]);
    assert_eq!(gate.available_permits(), 0);
}

#[tokio::test]
async fn a_board_removed_while_it_is_read_stays_removed() {
    let desk = Desk::new();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let gate: &Semaphore = &desk.services.gate;
    gate.forget_permits(gate.available_permits());
    desk.post("/api/refresh", json!({})).await;
    desk.delete("/api/boards/greenhouse:acme").await;
    gate.add_permits(1);
    finished(&desk).await;
    assert_eq!(desk.get("/api/boards").await.json(), json!([]));
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 0);
}

#[tokio::test]
async fn the_catalog_is_passed_on() {
    let catalog = Desk::new().get("/api/catalog").await.json();
    assert_eq!(names(&catalog, "company"), ["Acme"]);
}

// Applications

#[tokio::test]
async fn an_application_can_be_added_changed_and_deleted() {
    let desk = Desk::new();
    let added = desk
        .post("/api/applications", application("Acme", "saved"))
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
    let id = added.json()["id"].clone();
    let path = format!("/api/applications/{id}");

    let changed = desk.put(&path, application("Acme", "applied")).await;
    assert_eq!(changed.status, StatusCode::OK);
    assert_eq!(changed.json()["stage"], "applied");
    let history = desk.get(&format!("{path}/history")).await.json();
    assert_eq!(names(&history, "to"), ["saved", "applied"]);
    assert_eq!(
        desk.get("/api/applications").await.json(),
        json!([changed.json()])
    );
    let overview = desk.get("/api/overview").await.json();
    assert_eq!(
        overview["funnel"][1],
        json!({ "stage": "applied", "count": 1 })
    );

    assert_eq!(desk.delete(&path).await.status, StatusCode::NO_CONTENT);
    assert_eq!(desk.get("/api/applications").await.json(), json!([]));
    for missing in [
        desk.delete(&path).await,
        desk.put(&path, application("Acme", "offer")).await,
        desk.get(&format!("{path}/history")).await,
    ] {
        assert_eq!(missing.status, StatusCode::NOT_FOUND);
    }
    let unnamed = desk
        .post("/api/applications", application("", "saved"))
        .await;
    assert_eq!(unnamed.status, StatusCode::BAD_REQUEST);
    assert_eq!(unnamed.error(), "Add the company name.");
}

#[tokio::test]
async fn an_exported_cell_cannot_run_as_a_formula() {
    let desk = Desk::new();
    for company in ["=1+1", "+1", "-1", "@SUM(A1)", "Plain, \"quoted\" Café"] {
        desk.post("/api/applications", application(company, "offer"))
            .await;
    }
    let answer = desk.get("/api/export").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(answer.header(header::CONTENT_TYPE).starts_with("text/csv"));
    assert!(
        answer
            .header(header::CONTENT_DISPOSITION)
            .starts_with("attachment; filename=\"jobhelm-applications-")
    );
    let text = answer.text();
    let mut reader = csv::Reader::from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    assert_eq!(&reader.headers().unwrap()[0], "Company");
    let rows: Vec<_> = reader.records().map(Result::unwrap).collect();
    let mut companies: Vec<_> = rows.iter().map(|row| &row[0]).collect();
    companies.sort_unstable();
    assert_eq!(
        companies,
        ["'+1", "'-1", "'=1+1", "'@SUM(A1)", "Plain, \"quoted\" Café"]
    );
    assert_eq!(&rows[0][2], "Offer");
}

// Mail

async fn with_account() -> Desk {
    let desk = Desk::new();
    let account = json!({ "address": "sam@mail.example", "password": PASSWORD });
    let added = desk.post("/api/mail/accounts", account).await;
    assert_eq!(added.status, StatusCode::OK);
    desk
}

fn folder(name: &str, replies: Vec<jobhelm_core::Reply>, checkpoint: Option<u32>) -> FolderRead {
    FolderRead {
        folder: name.into(),
        replies,
        checkpoint: checkpoint.map(|last| json!({ "last_uid": last })),
        error: None,
    }
}

#[tokio::test]
async fn a_mail_account_is_added_only_when_its_password_works() {
    let desk = Desk::new();
    for (account, hint) in [
        (
            json!({ "address": "sam", "password": PASSWORD }),
            "email address",
        ),
        (
            json!({ "address": "sam@mail.example", "password": " " }),
            "password",
        ),
        (
            json!({ "address": "sam@mail.example", "password": "wrong" }),
            "refused",
        ),
        (
            json!({ "address": "sam@own.example", "password": PASSWORD }),
            "IMAP server",
        ),
        (
            json!({ "address": "sam@own.example", "host": "https://x/", "password": PASSWORD }),
            "name of the mail server",
        ),
    ] {
        let answer = desk.post("/api/mail/accounts", account).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert!(answer.error().contains(hint), "{}", answer.error());
    }
    assert!(desk.secrets.kept.lock().unwrap().is_empty());
    let status = desk.get("/api/mail").await.json();
    assert_eq!(status["accounts"], json!([]));

    let own = json!({
        "address": "sam@own.example", "host": "mail.own.example", "port": 1993,
        "password": PASSWORD,
    });
    let status = desk.post("/api/mail/accounts", own).await.json();
    assert_eq!(
        status["accounts"][0],
        json!({
            "address": "sam@own.example", "host": "mail.own.example", "port": 1993,
            "last_sync": null,
        })
    );
}

#[tokio::test]
async fn a_locked_password_store_adds_nothing() {
    let desk = Desk::new();
    *desk.secrets.broken.lock().unwrap() = true;
    let account = json!({ "address": "sam@mail.example", "password": PASSWORD });
    let answer = desk.post("/api/mail/accounts", account).await;
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(answer.error().contains("password store"));
    assert_eq!(desk.get("/api/mail").await.json()["accounts"], json!([]));
}

#[tokio::test]
async fn replies_become_suggestions_and_reading_continues_where_it_stopped() {
    let desk = with_account().await;
    let id = desk
        .post("/api/applications", application("Acme", "applied"))
        .await
        .json()["id"]
        .clone();
    let broken = FolderRead {
        folder: "Work".into(),
        error: Some("This folder could not be read.".into()),
        ..FolderRead::default()
    };
    *desk.services.mail.lock().unwrap() = Ok(vec![
        folder("INBOX", vec![reply("1", Signal::Interview)], Some(7)),
        broken,
    ]);
    let status = desk.post("/api/mail/sync", json!({})).await.json();
    assert!(status["last_sync"].is_string());
    assert_eq!(
        status["failures"],
        json!([{
            "address": "sam@mail.example", "folder": "Work",
            "error": "This folder could not be read.",
        }])
    );

    let suggestions = desk.get("/api/suggestions").await.json();
    assert_eq!(suggestions[0]["application_id"], id);
    assert_eq!(suggestions[0]["proposed_stage"], "interview");
    let path = format!("/api/suggestions/{}", suggestions[0]["id"]);
    let approve = json!({ "action": "approve", "application_id": id, "stage": "interview" });
    let decided = desk.post(&path, approve.clone()).await;
    assert_eq!(decided.status, StatusCode::NO_CONTENT);
    let again = desk.post(&path, approve).await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    let history = desk.get(&format!("/api/applications/{id}/history")).await;
    assert_eq!(history.json()[1]["by_email"], true);

    // The same message again is not a new suggestion.
    desk.post("/api/mail/sync", json!({})).await;
    assert_eq!(desk.get("/api/suggestions").await.json(), json!([]));
    let reads = desk.services.mail_reads.lock().unwrap();
    let MailRead {
        checkpoints,
        companies,
        password,
    } = &reads[1];
    assert_eq!(reads[0].checkpoints.len(), 0);
    assert_eq!(
        checkpoints.len(),
        1,
        "only the folder that was read to its end"
    );
    assert_eq!(checkpoints["INBOX"], json!({ "last_uid": 7 }));
    assert_eq!(companies, &["Acme"]);
    assert_eq!(password, PASSWORD);
}

#[tokio::test]
async fn a_suggestion_can_be_dismissed() {
    let desk = with_account().await;
    let read = folder("INBOX", vec![reply("1", Signal::Offer)], None);
    *desk.services.mail.lock().unwrap() = Ok(vec![read]);
    desk.post("/api/mail/sync", json!({})).await;
    let suggestions = desk.get("/api/suggestions").await.json();
    assert_eq!(suggestions[0]["application_id"], json!(null));
    let path = format!("/api/suggestions/{}", suggestions[0]["id"]);
    let dismissed = desk.post(&path, json!({ "action": "dismiss" })).await;
    assert_eq!(dismissed.status, StatusCode::NO_CONTENT);
    assert_eq!(desk.get("/api/suggestions").await.json(), json!([]));
    let missing = desk
        .post("/api/suggestions/99", json!({ "action": "dismiss" }))
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_mailbox_that_cannot_be_read_says_so_and_keeps_its_place() {
    let desk = with_account().await;
    *desk.services.mail.lock().unwrap() = Ok(vec![folder("INBOX", vec![], Some(7))]);
    let good = desk.post("/api/mail/sync", json!({})).await.json();
    *desk.services.mail.lock().unwrap() = failed("The mail server did not answer.");
    let bad = desk.post("/api/mail/sync", json!({})).await.json();
    assert_eq!(bad["last_sync"], good["last_sync"]);
    assert_eq!(bad["failures"][0]["folder"], json!(null));
    assert_eq!(
        bad["failures"][0]["error"],
        "The mail server did not answer."
    );

    desk.secrets.kept.lock().unwrap().clear();
    let missing = desk.post("/api/mail/sync", json!({})).await.json();
    let error = missing["failures"][0]["error"].as_str().unwrap();
    assert!(error.contains("password is missing"));
    let reads = desk.services.mail_reads.lock().unwrap();
    assert_eq!(reads.len(), 2);
    assert_eq!(reads[1].checkpoints["INBOX"], json!({ "last_uid": 7 }));
}

#[tokio::test]
async fn another_server_for_the_same_address_is_read_from_the_start() {
    let desk = with_account().await;
    *desk.services.mail.lock().unwrap() = Ok(vec![folder("INBOX", vec![], Some(7))]);
    desk.post("/api/mail/sync", json!({})).await;
    let moved = json!({
        "address": "sam@mail.example", "host": "new.mail.example", "password": PASSWORD,
    });
    desk.post("/api/mail/accounts", moved).await;
    desk.post("/api/mail/sync", json!({})).await;
    let reads = desk.services.mail_reads.lock().unwrap();
    assert!(reads[1].checkpoints.is_empty());
}

#[tokio::test]
async fn a_removed_mail_account_takes_its_password_with_it() {
    let desk = with_account().await;
    *desk.secrets.broken.lock().unwrap() = true;
    let path = "/api/mail/accounts/sam%40mail.example";
    let refused = desk.delete(path).await;
    assert_eq!(refused.status, StatusCode::INTERNAL_SERVER_ERROR);
    let status = desk.get("/api/mail").await.json();
    assert_eq!(names(&status["accounts"], "address"), ["sam@mail.example"]);

    *desk.secrets.broken.lock().unwrap() = false;
    assert_eq!(desk.delete(path).await.status, StatusCode::NO_CONTENT);
    assert!(desk.secrets.kept.lock().unwrap().is_empty());
    assert!(!desk.settings().await.contains("sam@mail.example"));
    assert_eq!(desk.delete(path).await.status, StatusCode::NOT_FOUND);
    let nothing = desk.post("/api/mail/sync", json!({})).await;
    assert_eq!(nothing.error(), "Add a mail account first.");
}

// CV

#[tokio::test]
async fn a_cv_is_read_kept_and_checked() {
    let desk = Desk::new();
    assert_eq!(desk.get("/api/cv").await.json(), json!(null));
    let early = desk.post("/api/cv/review", json!({})).await;
    assert_eq!(early.status, StatusCode::CONFLICT);
    assert_eq!(early.error(), "Add your CV first.");

    let saved = desk.upload("C:\\Users\\Sam\\cv.txt", b"Sam, nurse").await;
    assert_eq!(saved.status, StatusCode::OK);
    let expected = json!({ "file_name": "cv.txt", "text": "Sam, nurse" });
    assert_eq!(saved.json(), expected);

    for (name, content) in [
        ("a.txt", &b"\xff\xfe"[..]),
        ("b.txt", b"crash"),
        ("c.txt", b""),
    ] {
        let refused = desk.upload(name, content).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{name}");
        assert_ne!(refused.error(), "");
    }
    assert_eq!(
        desk.get("/api/cv").await.json(),
        expected,
        "the old one stays"
    );

    let review = desk.post("/api/cv/review", json!({})).await.json();
    assert_eq!(review["matched"], json!(["Sam, nurse"]));
    assert_eq!(review["missing"], json!([]));
    let pasted = json!({ "job_description": "Night shifts", "job_id": 99 });
    let review = desk.post("/api/cv/review", pasted).await.json();
    assert_eq!(review["missing"], json!(["Night shifts"]));
    let missing = desk.post("/api/cv/review", json!({ "job_id": 99 })).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_cv_upload_without_a_file_is_refused() {
    let desk = Desk::new();
    let answer = desk.put("/api/cv", json!({ "text": "Sam" })).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(answer.error().contains("file"));
}

// AI

async fn job_id(app: &App) -> i64 {
    app.with_store(|store| {
        let nurse = [posting("1", "Nurse")];
        store.record_board("greenhouse:acme", &nurse, true, Timestamp::now())?;
        Ok(store.jobs(&jobhelm_core::JobQuery::default())?.items[0].id)
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn ai_help_needs_a_provider_a_cv_and_a_job() {
    let desk = Desk::new();
    let id = job_id(&desk.app).await;
    let status = desk.get("/api/ai").await.json();
    assert_eq!(status["connected"], false);
    let request = json!({ "job_id": id, "notes": "Mention nights" });
    let answer = desk.post("/api/ai/cover-letter", request.clone()).await;
    assert!(answer.error().contains("Connect an AI provider"));

    let connect = json!({ "provider": "anthropic", "model": " some-model ", "key": KEY });
    let status = desk.put("/api/ai", connect).await.json();
    assert_eq!(
        status,
        json!({
            "connected": true, "provider": "anthropic", "model": "some-model",
            "base_url": null, "has_key": true,
        })
    );
    let answer = desk.post("/api/ai/cover-letter", request.clone()).await;
    assert_eq!(answer.error(), "Add your CV first.");
    desk.upload("cv.txt", b"Sam, nurse").await;
    let answer = desk.post("/api/ai/improve-cv", json!({})).await;
    assert!(answer.error().contains("Choose a job"));

    let letter = desk.post("/api/ai/cover-letter", request).await.json();
    assert_eq!(letter, json!({ "text": "Dear Acme" }));
    let advice = json!({ "job_description": "Nurse, nights" });
    let advice = desk.post("/api/ai/improve-cv", advice).await.json();
    assert!(advice["suggestions"].is_array());
    {
        let asked = desk.services.asked.lock().unwrap();
        let (ai, texts) = &asked[0];
        assert_eq!(ai.key.as_ref().unwrap().expose(), KEY);
        let job = "Nurse\nAcme\nLeeds\nWork as a Nurse.";
        assert_eq!(texts, &["Sam, nurse", job, "Mention nights"]);
        assert_eq!(asked[1].1, ["Sam, nurse", "Nurse, nights"]);
    }

    let no_question = desk.post("/api/ai/answer", json!({ "job_id": id })).await;
    assert_eq!(no_question.status, StatusCode::BAD_REQUEST);
    let question = json!({ "job_id": id, "question": "Why us?" });
    let busy = desk.post("/api/ai/answer", question).await;
    assert_eq!(busy.status, StatusCode::BAD_GATEWAY);
    assert_eq!(busy.error(), "The AI provider is busy. Try again later.");
}

#[tokio::test]
async fn a_saved_key_only_goes_where_it_was_entered_for() {
    let desk = Desk::new();
    let connect = |url: &str, key: Value| {
        let mut body = json!({
            "provider": "open_ai_compatible", "model": "m", "base_url": url,
        });
        if !key.is_null() {
            body["key"] = key;
        }
        body
    };
    let kept = || desk.secrets.kept.lock().unwrap().get("ai").cloned();
    desk.put("/api/ai", connect("https://ai.example/v1/", json!(KEY)))
        .await;
    assert_eq!(kept().as_deref(), Some(KEY));

    let same = desk
        .put("/api/ai", connect("https://ai.example/v1", json!(null)))
        .await;
    assert_eq!(same.json()["has_key"], true);
    assert_eq!(kept().as_deref(), Some(KEY));

    let other = desk
        .put("/api/ai", connect("https://other.example/v1", json!(null)))
        .await;
    assert_eq!(other.json()["has_key"], false);
    assert_eq!(kept(), None);

    desk.put("/api/ai", connect("https://ai.example/v1", json!(KEY)))
        .await;
    let emptied = desk
        .put("/api/ai", connect("https://ai.example/v1", json!("")))
        .await;
    assert_eq!(emptied.json()["has_key"], false);
    assert_eq!(kept(), None);
}

#[tokio::test]
async fn ai_settings_are_checked_and_can_be_removed() {
    let desk = Desk::new();
    let good = json!({ "provider": "anthropic", "model": "m", "key": KEY });
    desk.put("/api/ai", good).await;
    let compatible = |url: &str| json!({ "provider": "open_ai_compatible", "model": "m", "base_url": url, "key": KEY });
    for bad in [
        json!({}),
        json!({ "model": "m" }),
        json!({ "provider": "anthropic", "model": " " }),
        compatible(""),
        compatible("http://ai.example/v1"),
        compatible("http://localhost.evil.example"),
        compatible("http://localhost@evil.example"),
        compatible("ftp://ai.example"),
        compatible("ai.example"),
    ] {
        let answer = desk.put("/api/ai", bad.clone()).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let status = desk.get("/api/ai").await.json();
    assert_eq!(status["provider"], "anthropic", "nothing was changed");

    let local = compatible("http://localhost:11434/v1");
    assert_eq!(desk.put("/api/ai", local).await.status, StatusCode::OK);
    let removed = desk
        .put("/api/ai", json!({ "provider": null }))
        .await
        .json();
    assert_eq!(removed["connected"], false);
    assert!(desk.secrets.kept.lock().unwrap().is_empty());
}
