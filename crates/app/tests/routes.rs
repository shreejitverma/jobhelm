//! What each route does, through the router.

#![allow(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure report"
)]

mod common;

use std::{sync::atomic::AtomicBool, time::Duration};

use axum::http::{Method, StatusCode, header};
use common::{
    Answer, BOARD_FAILED, CV, Desk, KEY, MailRead, PASSWORD, application, board_failed, board_read,
    posting, reply,
};
use futures_util::StreamExt;
use jiff::Timestamp;
use jobhelm_app::{App, server};
use jobhelm_core::{Level, Posting, Signal, Workplace};
use jobhelm_mail::{Checkpoint, FolderRead, MailError};
use jobhelm_sources::{BoardRead, SourceError};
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

/// Sends a request, and hangs up before its answer, once `reached` is true.
async fn hang_up(request: impl Future<Output = Answer>, reached: impl AsyncFn() -> bool) {
    let waiting = async {
        while !reached().await {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::select! {
        _ = request => panic!("it was answered"),
        () = waiting => {}
    }
}

/// Waits until something is true.
async fn eventually(is_so: impl AsyncFn() -> bool) {
    for _ in 0..500 {
        if is_so().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("it never was");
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
        ("?levels=senior,entry", vec!["Cook", "Nurse"]),
        ("?levels=senior,entry&workplaces=on_site", vec!["Nurse"]),
        (
            "?posted_within_days=1&include_closed=true&include_hidden=false",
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
    assert_eq!(board["service"], "Greenhouse");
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

    desk.board("greenhouse:acme", Err(board_failed()));
    desk.post("/api/refresh", json!({})).await;
    let status = finished(&desk).await;
    assert_eq!(status["failures"][0]["error"], BOARD_FAILED);
    assert_eq!(status["failures"][0]["company"], "Acme");
    let board = desk.get("/api/boards").await.json()[0].clone();
    assert_eq!(board["error"], BOARD_FAILED);
    assert_eq!(board["last_read"], first["last_read"]);
    assert_eq!(board["open_jobs"], 1);

    let partly = BoardRead {
        problem: Some(board_failed()),
        ..board_read(&[], false)
    };
    desk.board("greenhouse:acme", Ok(partly));
    desk.post("/api/refresh", json!({})).await;
    let status = finished(&desk).await;
    let error = status["failures"][0]["error"].as_str().unwrap();
    assert!(error.starts_with(BOARD_FAILED) && error.contains("may still be shown"));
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
async fn a_board_is_read_to_the_end_when_the_page_is_reloaded() {
    let desk = Desk::new();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    let gate: &Semaphore = &desk.services.gate;
    gate.forget_permits(gate.available_permits());
    hang_up(
        desk.post("/api/boards", json!({ "url": "greenhouse:acme" })),
        async || !desk.services.board_reads.lock().unwrap().is_empty(),
    )
    .await;
    gate.add_permits(1);
    eventually(async || desk.get("/api/boards").await.json()[0]["open_jobs"] == 1).await;
}

#[tokio::test]
async fn a_board_is_not_read_more_often_than_its_service_allows() {
    let desk = Desk::new();
    *desk.services.min_interval.lock().unwrap() = Duration::from_hours(1);
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    desk.board("greenhouse:globex", Err(board_failed()));
    let reads = || desk.services.board_reads.lock().unwrap().len();
    let acme = json!({ "url": "greenhouse:acme" });
    let board = desk.post("/api/boards", acme.clone()).await.json();
    assert!(board["next_read"].is_string());
    desk.post("/api/boards", json!({ "url": "greenhouse:globex" }))
        .await;
    assert_eq!(reads(), 2);

    for _ in 0..3 {
        desk.post("/api/refresh", json!({})).await;
        let status = finished(&desk).await;
        assert_eq!(
            (&status["done"], &status["skipped"]),
            (&json!(2), &json!(2))
        );
        assert_eq!(names(&status["failures"], "key"), ["greenhouse:globex"]);
    }
    desk.post("/api/boards", acme.clone()).await;
    assert_eq!(reads(), 2);

    // Removing it and adding it again is no way around that, and its jobs return.
    desk.delete("/api/boards/greenhouse:acme").await;
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 0);
    let board = desk.post("/api/boards", acme).await.json();
    assert_eq!((reads(), &board["open_jobs"]), (2, &json!(1)));
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 1);

    *desk.services.min_interval.lock().unwrap() = Duration::ZERO;
    desk.post("/api/refresh", json!({})).await;
    finished(&desk).await;
    assert_eq!(reads(), 4);
}

#[tokio::test]
async fn a_feed_is_credited_and_its_partial_reads_are_no_failure() {
    let desk = Desk::new();
    let from_feed = |id: &str| Posting {
        source: "remotive".into(),
        ..posting(id, id)
    };
    desk.board(
        "remotive",
        Ok(board_read(&[from_feed("a"), from_feed("b")], false)),
    );
    let board = desk
        .post("/api/boards", json!({ "url": "remotive" }))
        .await
        .json();
    assert_eq!(board["company"], "Remotive");
    assert_eq!(
        (&board["is_feed"], &board["error"]),
        (&json!(true), &json!(null))
    );

    desk.board("remotive", Ok(board_read(&[from_feed("b")], false)));
    desk.post("/api/refresh", json!({})).await;
    assert_eq!(finished(&desk).await["failures"], json!([]));
    let page = desk.get("/api/jobs").await.json();
    assert_eq!(page["total"], 2, "one that left the feed may still be open");
    assert_eq!(page["items"][0]["service"], "Remotive");
    assert_eq!(page["items"][0]["from_feed"], true);
}

#[tokio::test]
async fn a_feed_job_that_no_read_lists_for_thirty_days_closes() {
    let desk = Desk::new();
    let old = Posting {
        source: "remotive".into(),
        ..posting("old", "old")
    };
    let recent = Posting {
        source: "remotive".into(),
        ..posting("recent", "recent")
    };
    desk.app
        .with_store(move |store| {
            let ago = |days: i64| Timestamp::now() - jiff::SignedDuration::from_hours(24 * days);
            store.record_board("remotive", &[old], false, ago(31))?;
            store.record_board("remotive", &[recent], false, ago(29))
        })
        .await
        .unwrap();
    desk.board("remotive", Ok(board_read(&[], false)));
    desk.post("/api/boards", json!({ "url": "remotive" })).await;
    let page = desk.get("/api/jobs").await.json();
    assert_eq!(names(&page["items"], "title"), ["recent"]);
}

#[tokio::test]
async fn opening_a_job_fetches_a_description_its_list_leaves_out() {
    let desk = Desk::new();
    let listed = Posting {
        description: String::new(),
        ..posting("1", "Nurse")
    };
    desk.board("greenhouse:acme", Ok(board_read(&[listed], true)));
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let id = desk.get("/api/jobs").await.json()["items"][0]["id"].clone();
    let path = format!("/api/jobs/{id}");
    let describe = |answer| {
        let mut descriptions = desk.services.descriptions.lock().unwrap();
        descriptions.insert("1".into(), answer);
    };

    describe(Err(board_failed()));
    let job = desk.get(&path).await;
    assert_eq!(job.status, StatusCode::OK);
    let job = job.json();
    assert_eq!(job["title"], "Nurse");
    assert_eq!(job["description_error"], BOARD_FAILED);
    desk.post("/api/cvs", json!({ "text": CV })).await;
    let review = desk.post("/api/cv/review", json!({ "job_id": id })).await;
    assert_eq!(review.status, StatusCode::BAD_GATEWAY);

    describe(Ok(Some("You must know Excel.".into())));
    let job = desk.get(&path).await.json();
    assert_eq!(job["description"], "You must know Excel.");
    assert_eq!(job["description_error"], json!(null));
    describe(Err(board_failed())); // It is fetched only once.
    assert_eq!(desk.get(&path).await.json(), job);
    let review = desk.post("/api/cv/review", json!({ "job_id": id })).await;
    assert_eq!(review.json()["missing"], json!(["Excel"]));

    assert_eq!(desk.get("/api/jobs/99").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_catalog_is_passed_on() {
    let catalog = Desk::new().get("/api/catalog").await.json();
    assert!(names(&catalog, "board").contains(&"greenhouse:aclu".to_owned()));
    let feeds: Vec<_> = catalog.as_array().unwrap()[..3].iter().collect();
    assert!(feeds.iter().all(|feed| feed["is_feed"] == true));
}

// Applications

#[tokio::test]
async fn an_undone_move_leaves_the_history_and_the_counts() {
    let desk = Desk::new();
    let added = desk
        .post("/api/applications", application("Acme", "applied"))
        .await
        .json();
    let path = format!("/api/applications/{}", added["id"]);
    let overview = desk.get("/api/overview").await.json();

    let mut update = application("Acme", "offer");
    update["updated_at"] = added["updated_at"].clone();
    let moved = desk.put(&path, update).await.json();
    let mut undo = application("Acme", "applied");
    undo["updated_at"] = moved["updated_at"].clone();
    undo["undoes"] = added["updated_at"].clone();
    let refused = desk.put(&path, undo.clone()).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    undo["undoes"] = moved["updated_at"].clone();
    let undone = desk.put(&path, undo).await;
    assert_eq!(undone.status, StatusCode::OK);

    let history = desk.get(&format!("{path}/history")).await.json();
    assert_eq!(names(&history, "to"), ["applied"]);
    let after = desk.get("/api/overview").await.json();
    assert_eq!(after["funnel"], overview["funnel"]);
    assert_eq!(after["rates"], overview["rates"]);
}

#[tokio::test]
async fn an_application_can_be_added_changed_and_deleted() {
    let desk = Desk::new();
    let added = desk
        .post("/api/applications", application("Acme", "saved"))
        .await;
    assert_eq!(added.status, StatusCode::CREATED);
    let id = added.json()["id"].clone();
    let path = format!("/api/applications/{id}");

    let mut update = application("Acme", "applied");
    let unversioned = desk.put(&path, update.clone()).await;
    assert_eq!(unversioned.status, StatusCode::BAD_REQUEST);
    update["updated_at"] = added.json()["updated_at"].clone();
    let changed = desk.put(&path, update.clone()).await;
    assert_eq!(changed.status, StatusCode::OK);
    assert_eq!(changed.json()["stage"], "applied");
    let history = desk.get(&format!("{path}/history")).await.json();
    assert_eq!(names(&history, "to"), ["saved", "applied"]);
    assert_eq!(
        desk.get("/api/applications").await.json(),
        json!([changed.json()])
    );
    // A page that still shows the first version.
    update["stage"] = json!("saved");
    let refused = desk.put(&path, update.clone()).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert!(refused.error().contains("changed after you opened it"));
    assert_eq!(
        desk.get("/api/applications").await.json(),
        json!([changed.json()])
    );
    let overview = desk.get("/api/overview").await.json();
    assert_eq!(
        overview["funnel"][1],
        json!({ "stage": "applied", "count": 1 })
    );

    let version = |application: &Value| {
        let updated_at = application["updated_at"].as_str().unwrap();
        format!("{path}?updated_at={updated_at}")
    };
    assert_eq!(desk.delete(&path).await.status, StatusCode::BAD_REQUEST);
    let refused = desk.delete(&version(&added.json())).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert!(refused.error().contains("changed after you opened it"));
    let current = version(&changed.json());
    assert_eq!(desk.delete(&current).await.status, StatusCode::NO_CONTENT);
    assert_eq!(desk.get("/api/applications").await.json(), json!([]));
    for missing in [
        desk.delete(&current).await,
        desk.put(&path, update).await,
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

fn checkpoint(last_uid: u32) -> Checkpoint {
    Checkpoint {
        uid_validity: 1,
        last_uid,
        since: "2026-05-11".parse().unwrap(),
        companies: vec!["Acme".into()],
    }
}

fn folder(name: &str, replies: Vec<jobhelm_core::Reply>, last_uid: Option<u32>) -> FolderRead {
    FolderRead {
        folder: name.into(),
        read: replies.len(),
        replies,
        checkpoint: last_uid.map(checkpoint),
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
            json!({ "address": "sam@gmail.com", "host": "imap.own.example", "password": PASSWORD }),
            "did not send it your password",
        ),
        (
            json!({ "address": "sam@outlook.com", "host": "imap.own.example", "password": PASSWORD }),
            "Microsoft",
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
async fn a_mail_account_that_cannot_be_saved_leaves_the_password_as_it_was() {
    let desk = Desk::new();
    let name = "mail:sam@mail.example at imap.mail.example:993";
    let account = json!({ "address": "sam@mail.example", "password": PASSWORD });
    // An entry that cannot be read stands for a database that fails.
    desk.app
        .with_store(|store| store.put("mail_account:sam@mail.example", &"damaged"))
        .await
        .unwrap();

    let refused = desk.post("/api/mail/accounts", account.clone()).await;
    assert_eq!(refused.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(desk.secrets.kept.lock().unwrap().is_empty());

    let earlier = "an earlier password".to_owned();
    desk.secrets
        .kept
        .lock()
        .unwrap()
        .insert(name.to_owned(), earlier.clone());
    let refused = desk.post("/api/mail/accounts", account).await;
    assert_eq!(refused.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(desk.secrets.kept.lock().unwrap()[name], earlier);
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
        error: Some("the connection to the mail server was lost".into()),
        ..folder("Work", vec![], None)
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
            "error": "The connection to the mail server was lost.",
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
        unread_since: _,
    } = &reads[1];
    assert_eq!(reads[0].checkpoints.len(), 0);
    assert_eq!(
        checkpoints.len(),
        1,
        "only the folder that was read to its end"
    );
    assert_eq!(checkpoints["INBOX"], checkpoint(7));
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
    *desk.services.mail.lock().unwrap() = Err(MailError::TimedOut);
    let bad = desk.post("/api/mail/sync", json!({})).await.json();
    assert_eq!(bad["last_sync"], good["last_sync"]);
    assert_eq!(bad["failures"][0]["folder"], json!(null));
    assert_eq!(
        bad["failures"][0]["error"],
        "The mail server took too long to answer."
    );

    desk.secrets.kept.lock().unwrap().clear();
    let missing = desk.post("/api/mail/sync", json!({})).await.json();
    let error = missing["failures"][0]["error"].as_str().unwrap();
    assert!(error.contains("password is missing"));
    let reads = desk.services.mail_reads.lock().unwrap();
    assert_eq!(reads.len(), 2);
    assert_eq!(reads[1].checkpoints["INBOX"], checkpoint(7));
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
    assert_eq!(desk.get("/api/cvs").await.json(), json!([]));
    let early = desk.post("/api/cv/review", json!({})).await;
    assert_eq!(early.status, StatusCode::CONFLICT);
    assert_eq!(early.error(), "Add your CV first.");

    let saved = desk
        .upload("C:\\Users\\Sam\\ward cv.txt", CV.as_bytes())
        .await;
    assert_eq!(saved.status, StatusCode::CREATED);
    let saved = saved.json();
    assert_eq!(saved["file_name"], "ward cv.txt");
    assert_eq!(
        (&saved["name"], &saved["is_main"]),
        (&json!("ward cv"), &json!(true))
    );
    assert!(saved["text"].as_str().unwrap().contains("Sam Ruiz"));
    let path = format!("/api/cvs/{}", saved["id"]);

    for (name, content) in [("a.pdf", &b"%PDF-1.7 broken"[..]), ("b.txt", b"")] {
        let based = format!("{path}?based_on={}", saved["updated_at"].as_str().unwrap());
        let refused = desk.upload_to(Method::PUT, &based, name, content).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{name}");
        assert_ne!(refused.error(), "");
    }
    assert_eq!(desk.get(&path).await.json(), saved, "the old one stays");

    let review = desk.post("/api/cv/review", json!({})).await.json();
    assert!(review["score"].as_u64().unwrap() > 50);
    assert_eq!(review["groups"].as_array().unwrap().len(), 6);
    assert_eq!(review["job"], json!(null));
    let pasted = json!({
        "job_description": "Requirements: triage and phlebotomy. You must know Excel.",
        "job_id": 99,
    });
    let with_job = desk.post("/api/cv/review", pasted).await.json();
    assert_eq!(with_job["missing"], json!(["Excel"]));
    assert_eq!(with_job["score"], review["score"]);
    let missing = desk.post("/api/cv/review", json!({ "job_id": 99 })).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn several_cvs_have_names_and_one_is_the_main_one() {
    let desk = Desk::new();
    let ward = desk.post("/api/cvs", json!({ "text": CV })).await.json();
    let clinic = CV.replace("Triage, phlebotomy", "Triage, Excel");
    let clinic = desk.upload("clinic.txt", clinic.as_bytes()).await.json();
    assert_eq!(ward["name"], "My CV");
    assert_eq!(clinic["is_main"], false);

    let job = "Requirements: you must know Excel.";
    let missing = async |cv: Option<&Value>| {
        let mut request = json!({ "job_description": job });
        if let Some(cv) = cv {
            request["cv_id"] = cv["id"].clone();
        }
        desk.post("/api/cv/review", request).await.json()["missing"].clone()
    };
    assert_eq!(missing(None).await, json!(["Excel"]));
    assert_eq!(missing(Some(&clinic)).await, json!([]));

    let path = format!("/api/cvs/{}", clinic["id"]);
    let renamed = desk
        .put(&format!("{path}/name"), json!({ "name": "Clinic" }))
        .await;
    assert_eq!(renamed.json()["name"], "Clinic");
    let taken = desk
        .put(&format!("{path}/name"), json!({ "name": "My CV" }))
        .await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    desk.post(&format!("{path}/main"), json!({})).await;
    assert_eq!(missing(None).await, json!([]));
    assert_eq!(
        names(&desk.get("/api/cvs").await.json(), "name"),
        ["Clinic", "My CV"]
    );

    let mut sent = application("Acme", "applied");
    sent["cv_id"] = clinic["id"].clone();
    desk.post("/api/applications", sent).await;
    let note = json!({ "question": "What went well?", "answer": "Triage", "based_on": null });
    desk.put(&format!("{path}/answers"), note).await;
    removed_only_as_seen(
        &desk,
        &path,
        &clinic["changed_at"],
        &desk.get(&path).await.json()["changed_at"],
    )
    .await;
    let applications = desk.get("/api/applications").await.json();
    assert_eq!(applications[0]["cv_name"], "Clinic");
    assert_eq!(desk.get(&path).await.status, StatusCode::NOT_FOUND);
    for empty in [json!({ "text": "  " }), json!({})] {
        let refused = desk.post("/api/cvs", empty).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn an_old_page_cannot_replace_a_newer_cv() {
    let desk = Desk::new();
    let first = desk.post("/api/cvs", json!({ "text": CV })).await.json();
    let replace = async |based_on: &str, text: &str| {
        let path = format!("/api/cvs/{}?based_on={based_on}", first["id"]);
        desk.put(&path, json!({ "text": text })).await
    };
    let seen = first["updated_at"].as_str().unwrap();
    assert_eq!(replace(seen, "Second version").await.status, StatusCode::OK);
    let stale = replace(seen, "From an old page").await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    let path = format!("/api/cvs/{}", first["id"]);
    assert_eq!(desk.get(&path).await.json()["text"], "Second version");
    let unsaid = desk.put(&path, json!({ "text": "x" })).await;
    assert_eq!(unsaid.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_cv_upload_without_a_file_is_refused() {
    let desk = Desk::new();
    let request = common::change(Method::POST, "/api/cvs")
        .header(header::CONTENT_TYPE, "multipart/form-data; boundary=edge")
        .body("--edge--\r\n".into())
        .unwrap();
    let answer = desk.send(request).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(answer.error().contains("file"));
}

#[tokio::test]
async fn the_employer_is_not_a_term_that_a_cv_lacks() {
    let desk = Desk::new();
    desk.post("/api/cvs", json!({ "text": CV })).await;
    let asks = Posting {
        company: "ACME".into(),
        description: "Requirements: experience with ACME and Excel.".into(),
        ..posting("1", "Nurse")
    };
    desk.app
        .with_store(move |store| {
            store.record_board("greenhouse:acme", &[asks], true, Timestamp::now())
        })
        .await
        .unwrap();
    let id = desk.get("/api/jobs").await.json()["items"][0]["id"].clone();
    let review = desk.post("/api/cv/review", json!({ "job_id": id })).await;
    assert_eq!(review.json()["missing"], json!(["Excel"]));
}

#[tokio::test]
async fn a_short_employer_name_is_not_cut_out_of_other_words() {
    let desk = Desk::new();
    desk.post("/api/cvs", json!({ "text": CV })).await;
    let asks = Posting {
        company: "Ro".into(),
        description: "Requirements: experience with Route planning at Ro.".into(),
        ..posting("1", "Driver")
    };
    desk.app
        .with_store(move |store| {
            store.record_board("greenhouse:acme", &[asks], true, Timestamp::now())
        })
        .await
        .unwrap();
    let id = desk.get("/api/jobs").await.json()["items"][0]["id"].clone();
    let review = desk.post("/api/cv/review", json!({ "job_id": id })).await;
    assert_eq!(review.json()["missing"], json!(["Route planning"]));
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
    assert_eq!(status["provider"], json!(null));
    let request = json!({ "job_id": id, "notes": "Mention nights" });
    let answer = desk.post("/api/ai/cover-letter", request.clone()).await;
    assert!(answer.error().contains("Connect an AI provider"));

    let connect = json!({ "provider": "anthropic", "model": " some-model ", "key": KEY });
    let status = desk.put("/api/ai", connect).await.json();
    assert_eq!(
        status,
        json!({
            "provider": "anthropic", "model": "some-model",
            "base_url": null, "has_key": true,
        })
    );
    let answer = desk.post("/api/ai/cover-letter", request.clone()).await;
    assert_eq!(answer.error(), "Add your CV first.");
    desk.upload("cv.txt", b"Sam Ruiz, nurse on 3 wards").await;
    let answer = desk.post("/api/ai/improve-cv", json!({})).await;
    assert!(answer.error().contains("Choose a job"));

    let letter = desk.post("/api/ai/cover-letter", request).await.json();
    assert_eq!(letter["text"], "Dear Acme, I managed 12 wards.");
    // The employer's name is expected. The number is not in the CV.
    assert_eq!(names(&letter["warnings"], "text"), ["12"]);
    let advice = json!({ "job_description": "Nurse, nights" });
    let advice = desk.post("/api/ai/improve-cv", advice).await.json();
    assert_eq!(advice["edits"][0]["suggested"], "Ward nurse");
    {
        let asked = desk.services.asked.lock().unwrap();
        let (ai, texts) = &asked[0];
        assert_eq!(ai.key.as_ref().unwrap().expose(), KEY);
        let job = "Nurse\nAcme\nLeeds\nWork as a Nurse.";
        assert_eq!(
            texts,
            &["Sam Ruiz, nurse on 3 wards", job, "Mention nights"]
        );
        assert_eq!(asked[1].1, ["Sam Ruiz, nurse on 3 wards", "Nurse, nights"]);
    }

    let no_question = desk.post("/api/ai/answer", json!({ "job_id": id })).await;
    assert_eq!(no_question.status, StatusCode::BAD_REQUEST);
    let question = json!({ "job_id": id, "question": "Why us?" });
    let busy = desk.post("/api/ai/answer", question).await;
    assert_eq!(busy.status, StatusCode::BAD_GATEWAY);
    assert_eq!(busy.error(), "The AI provider is busy. Try again later.");
}

#[tokio::test]
async fn models_are_suggested() {
    let models = Desk::new().get("/api/ai/models").await.json();
    assert!(names(&models, "model").contains(&"claude-opus-5-6".to_owned()));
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
    let kept = || desk.secrets.only("ai:");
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
async fn a_locked_password_store_changes_no_ai_settings() {
    let desk = Desk::new();
    let connect = |url: &str, key: &str| json!({ "provider": "open_ai_compatible", "model": "m", "base_url": url, "key": key });
    let before = desk
        .put("/api/ai", connect("https://ai.example/v1", KEY))
        .await
        .json();
    *desk.secrets.broken.lock().unwrap() = true;
    for change in [
        connect("https://ai.example/v1", "another key"),
        connect("https://other.example/v1", "another key"),
        connect("https://other.example/v1", ""),
        json!({ "provider": null }),
    ] {
        let refused = desk.put("/api/ai", change.clone()).await;
        assert_eq!(refused.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(refused.error().contains("password store"), "{change}");
        assert_eq!(desk.get("/api/ai").await.json(), before, "{change}");
    }
    let kept = desk.secrets.only("ai:");
    assert_eq!(kept.as_deref(), Some(KEY));
}

#[tokio::test]
#[expect(
    clippy::await_holding_lock,
    reason = "the lock stands for a question from the system's password store"
)]
async fn ai_settings_stay_without_their_key_while_it_is_changed() {
    let desk = Desk::new();
    let connect = |url: &str, key: &str| json!({ "provider": "open_ai_compatible", "model": "m", "base_url": url, "key": key });
    let mut before = desk
        .put("/api/ai", connect("https://ai.example/v1", KEY))
        .await
        .json();
    before["has_key"] = json!(false);
    for (change, moved_to) in [
        (
            connect("https://other.example/v1", "another key"),
            json!("https://other.example/v1"),
        ),
        (json!({ "provider": null }), json!(null)),
    ] {
        let question = desk.secrets.kept.lock().unwrap();
        hang_up(desk.put("/api/ai", change), async || {
            desk.get("/api/ai").await.json()["has_key"] == false
        })
        .await;
        assert_eq!(desk.get("/api/ai").await.json(), before);
        drop(question);
        eventually(async || desk.get("/api/ai").await.json()["base_url"] == moved_to).await;
        before["base_url"] = moved_to;
    }
    assert_eq!(desk.get("/api/ai").await.json()["provider"], json!(null));
}

#[tokio::test]
#[expect(
    clippy::await_holding_lock,
    reason = "the lock stands for a question from the system's password store"
)]
async fn ai_settings_are_saved_when_the_page_is_reloaded() {
    let desk = Desk::new();
    let connect = |key: &str| json!({ "provider": "anthropic", "model": "m", "key": key });
    desk.put("/api/ai", connect(KEY)).await;
    let question = desk.secrets.kept.lock().unwrap();
    hang_up(desk.put("/api/ai", connect("another key")), async || {
        desk.get("/api/ai").await.json()["has_key"] == false
    })
    .await;
    drop(question);
    eventually(async || desk.get("/api/ai").await.json()["has_key"] == true).await;
    let kept = desk.secrets.only("ai:");
    assert_eq!(kept.as_deref(), Some("another key"));
}

#[tokio::test]
#[expect(
    clippy::await_holding_lock,
    reason = "the lock stands for a question from the system's password store"
)]
async fn ai_changes_and_requests_take_turns_so_a_key_stays_with_its_address() {
    let desk = Desk::new();
    let id = job_id(&desk.app).await;
    desk.upload("cv.txt", b"Sam Ruiz, nurse on 3 wards").await;
    let connect = |url: &str, model: &str| json!({ "provider": "open_ai_compatible", "model": model, "base_url": url });
    let mut first = connect("https://one.example/v1", "m");
    first["key"] = json!("key one");
    desk.put("/api/ai", first).await;

    let mut moved = connect("https://two.example/v1", "m");
    moved["key"] = json!("key two");
    let renamed = connect("https://two.example/v1", "better");
    let request = json!({ "job_id": id });
    let question = desk.secrets.kept.lock().unwrap();
    let mut changes = std::pin::pin!(async {
        tokio::join!(desk.put("/api/ai", moved), async {
            eventually(async || desk.get("/api/ai").await.json()["has_key"] == false).await;
            tokio::join!(
                desk.put("/api/ai", renamed),
                desk.post("/api/ai/cover-letter", request),
            )
        })
    });
    let early = tokio::time::timeout(Duration::from_secs(1), &mut changes).await;
    assert!(early.is_err(), "the password store has not answered yet");
    drop(question);
    let (moved, (renamed, letter)) = changes.await;

    assert_eq!(moved.status, StatusCode::OK);
    assert_eq!(renamed.json()["has_key"], true, "the key was kept");
    assert_eq!(letter.status, StatusCode::OK, "{}", letter.text());
    let status = desk.get("/api/ai").await.json();
    assert_eq!(status["base_url"], "https://two.example/v1");
    assert_eq!(status["model"], "better");
    let kept = desk.secrets.only("ai:");
    assert_eq!(kept.as_deref(), Some("key two"));
    let asked = desk.services.asked.lock().unwrap();
    let ai = &asked[0].0;
    assert_eq!(ai.base_url.as_deref(), Some("https://two.example/v1"));
    assert_eq!(ai.key.as_ref().unwrap().expose(), "key two");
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
    assert_eq!(removed["provider"], json!(null));
    assert!(desk.secrets.kept.lock().unwrap().is_empty());
}

// Jobs the user adds

#[tokio::test]
async fn a_job_on_a_supported_board_needs_only_its_link() {
    let desk = Desk::new();
    *desk.services.min_interval.lock().unwrap() = Duration::from_hours(1);
    let postings = [posting("1", "Nurse"), posting("2", "Cook")];
    desk.board("greenhouse:acme", Ok(board_read(&postings, true)));
    let link = |id: u8| json!({ "url": format!("https://boards.example/acme/{id}?from=a-friend") });

    let added = desk.post("/api/jobs", link(1)).await;
    assert_eq!(added.status, StatusCode::OK);
    let added = added.json();
    assert_eq!(
        (&added["job"]["title"], &added["is_new"]),
        (&json!("Nurse"), &json!(true))
    );
    assert_eq!(added["can_follow"], "greenhouse:acme");
    assert_eq!(added["job"]["added_by_user"], false);
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 1);
    assert_eq!(
        desk.get("/api/boards").await.json(),
        json!([]),
        "not followed"
    );

    // A second job from the same employer does not read its board again, and
    // neither does following it.
    assert_eq!(desk.post("/api/jobs", link(2)).await.json()["is_new"], true);
    assert_eq!(
        desk.post("/api/jobs", link(2)).await.json()["is_new"],
        false
    );
    let board = desk
        .post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await
        .json();
    assert_eq!(board["open_jobs"], 2);
    assert_eq!(desk.services.board_reads.lock().unwrap().len(), 1);
    let again = desk.post("/api/jobs", link(1)).await.json();
    assert_eq!(
        (&again["is_new"], &again["can_follow"]),
        (&json!(false), &json!(null))
    );

    let gone = desk.post("/api/jobs", link(9)).await;
    assert_eq!(gone.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(gone.error().contains("Copy the text"));
}

/// What was stored long ago is not shown as today's job.
#[tokio::test]
async fn a_link_to_a_stored_job_asks_the_employer_again() {
    let desk = Desk::new();
    let old = [
        posting("1", "Nurse"),
        posting("2", "Cook"),
        posting("3", "Baker"),
    ];
    desk.board("greenhouse:acme", Ok(board_read(&old, true)));
    let add = async |id: u8| {
        let link = json!({ "url": format!("https://boards.example/acme/{id}") });
        desk.post("/api/jobs", link).await
    };
    let reads = || desk.services.board_reads.lock().unwrap().len();
    assert_eq!(add(1).await.json()["is_new"], true);
    assert_eq!(reads(), 1);

    // The page changed since, and no longer has the baker.
    let mut cook = posting("2", "Cook");
    cook.description = "Now with a new text.".into();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse"), cook], true)),
    );
    let added = add(2).await.json();
    assert_eq!(reads(), 2);
    assert_eq!(added["is_new"], true);
    assert_eq!(added["job"]["description"], "Now with a new text.");
    let gone = add(3).await.json();
    assert_eq!(gone["is_new"], false);
    assert_ne!(gone["job"]["closed_at"], json!(null));
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 2);

    // Without an answer, JobHelm does not say that the job is there.
    desk.board(
        "greenhouse:acme",
        Err(SourceError::Format {
            host: "boards.example".into(),
        }),
    );
    let unknown = add(3).await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);
    desk.board(
        "greenhouse:acme",
        Err(SourceError::NotFound {
            board: "greenhouse:acme".into(),
        }),
    );
    assert_eq!(add(3).await.json()["is_new"], false);
}

/// A job that its employer closed does not open again from its link.
#[tokio::test]
async fn a_link_to_a_job_that_was_closed_says_so() {
    let desk = Desk::new();
    *desk.services.min_interval.lock().unwrap() = Duration::from_hours(6);
    let mut nurse = posting("1", "Nurse");
    nurse.description = String::new();
    desk.board("greenhouse:acme", Ok(board_read(&[nurse], true)));
    desk.services
        .descriptions
        .lock()
        .unwrap()
        .insert("1".into(), Err(SourceError::JobClosed));
    let link = json!({ "url": "https://boards.example/acme/1" });
    for _ in 0..2 {
        let added = desk.post("/api/jobs", link.clone()).await.json();
        assert_eq!(added["is_new"], false);
        assert_ne!(added["job"]["closed_at"], json!(null));
    }
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 0);
}

/// A feed has the jobs of many employers, so it is not one to follow.
#[tokio::test]
async fn a_job_from_a_feed_does_not_offer_to_follow_its_employer() {
    let desk = Desk::new();
    let listed = Posting {
        source: "remotive".into(),
        url: "https://remotive.com/jobs/1".into(),
        ..posting("1", "Nurse")
    };
    desk.board("remotive", Ok(board_read(&[listed], false)));
    let link = json!({ "url": "https://remotive.com/jobs/1" });
    let added = desk.post("/api/jobs", link).await.json();
    assert_eq!(added["is_new"], true);
    assert_eq!(added["can_follow"], json!(null));
    let named = json!({ "url": "remotive", "company": "Acme" });
    let board = desk.post("/api/boards", named).await.json();
    assert_eq!(board["company"], "Remotive");
}

/// What a partial read did not list may still be there.
#[tokio::test]
async fn a_partial_read_does_not_say_that_a_job_is_gone() {
    let desk = Desk::new();
    let all = [posting("1", "Nurse"), posting("2", "Cook")];
    desk.board("greenhouse:acme", Ok(board_read(&all, true)));
    let add = async |id: u8| {
        let link = json!({ "url": format!("https://boards.example/acme/{id}") });
        desk.post("/api/jobs", link).await
    };
    add(1).await;
    let part = BoardRead {
        problem: Some(SourceError::Format {
            host: "boards.example".into(),
        }),
        ..board_read(&all[..1], false)
    };
    desk.board("greenhouse:acme", Ok(part));
    let unknown = add(2).await;
    assert_eq!(unknown.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        unknown.error().contains("could not read"),
        "{}",
        unknown.error()
    );
}

#[tokio::test]
async fn a_new_job_of_a_followed_employer_is_new_and_a_hidden_one_is_shown() {
    let desk = Desk::new();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let both = [posting("1", "Nurse"), posting("2", "Cook")];
    desk.board("greenhouse:acme", Ok(board_read(&both, true)));
    let add = async |id: u8| {
        let link = json!({ "url": format!("https://boards.example/acme/{id}") });
        desk.post("/api/jobs", link).await.json()
    };
    assert_eq!(add(2).await["is_new"], true);
    let again = add(2).await;
    assert_eq!(again["is_new"], false);

    let id = &again["job"]["id"];
    desk.post(&format!("/api/jobs/{id}/hidden"), json!({ "hidden": true }))
        .await;
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 1);
    let shown = add(2).await;
    assert_eq!(shown["is_new"], false);
    assert_eq!(shown["job"]["hidden"], false);
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 2);

    let text = json!({ "url": "", "title": "Cook", "company": "Initech", "text": "Cook for us" });
    let mine = desk.post("/api/jobs", text.clone()).await.json();
    let id = &mine["job"]["id"];
    desk.post(&format!("/api/jobs/{id}/hidden"), json!({ "hidden": true }))
        .await;
    desk.post("/api/jobs", text).await;
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 3);
}

/// Adding a job by its link shows it, also when it was hidden before.
#[tokio::test]
async fn a_hidden_job_is_shown_when_its_link_is_added() {
    let desk = Desk::new();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let id = desk.get("/api/jobs").await.json()["items"][0]["id"].clone();
    desk.post(&format!("/api/jobs/{id}/hidden"), json!({ "hidden": true }))
        .await;
    desk.delete("/api/boards/greenhouse:acme").await;
    let link = json!({ "url": "https://boards.example/acme/1" });
    assert_eq!(desk.post("/api/jobs", link).await.json()["is_new"], true);
    assert_eq!(desk.get("/api/jobs").await.json()["total"], 1);
}

#[tokio::test]
async fn a_job_from_anywhere_else_is_kept_as_text() {
    let desk = Desk::new();
    let url = "https://www.linkedin.com/jobs/view/7";
    let only_link = desk.post("/api/jobs", json!({ "url": url })).await;
    assert_eq!(only_link.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(only_link.error().starts_with("This site does not allow"));
    assert!(desk.services.board_reads.lock().unwrap().is_empty());

    let mut new = json!({
        "url": url, "title": "Senior Nurse", "company": "Initech", "location": "Leeds",
        "text": "You must know Excel. Salary £30,000 per year",
    });
    let added = desk.post("/api/jobs", new.clone()).await.json();
    assert_eq!(
        (&added["is_new"], &added["can_follow"]),
        (&json!(true), &json!(null))
    );
    let job = added["job"].clone();
    assert_eq!(
        (&job["level"], &job["pay"]),
        (&json!("senior"), &json!(null))
    );
    assert_eq!(job["added_by_user"], true);

    // The same link with a better text brings the job up to date.
    new["text"] = "You must know Excel and QuickBooks.".into();
    new["replace"] = true.into();
    let again = desk.post("/api/jobs", new.clone()).await.json();
    assert_eq!(
        (&again["is_new"], &again["job"]["id"]),
        (&json!(false), &job["id"])
    );
    desk.post("/api/cvs", json!({ "text": CV })).await;
    let review = desk
        .post("/api/cv/review", json!({ "job_id": job["id"] }))
        .await;
    assert_eq!(review.json()["missing"], json!(["Excel", "QuickBooks"]));

    // Without a link, the text tells jobs apart.
    new.as_object_mut().unwrap().remove("url");
    assert_eq!(
        desk.post("/api/jobs", new.clone()).await.json()["is_new"],
        true
    );
    assert_eq!(
        desk.post("/api/jobs", new.clone()).await.json()["is_new"],
        false
    );
    for (field, value) in [
        ("title", " "),
        ("company", ""),
        ("url", "javascript:alert(1)"),
    ] {
        let mut bad = new.clone();
        bad[field] = value.into();
        let refused = desk.post("/api/jobs", bad).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{field}");
    }
    assert_eq!(
        desk.post("/api/jobs", json!({})).await.status,
        StatusCode::BAD_REQUEST
    );

    let path = format!("/api/jobs/{}", job["id"]);
    let now = desk.get(&path).await.json();
    assert_eq!(now["title"], "Senior Nurse");
    removed_only_as_seen(&desk, &path, &job["described_at"], &now["described_at"]).await;
    let mut undo = new.clone();
    undo["must_be_new"] = true.into();
    let refused = desk.post("/api/jobs", undo).await;
    assert_eq!(refused.status, StatusCode::CONFLICT, "it is there already");
    assert_eq!(desk.get(&path).await.status, StatusCode::NOT_FOUND);
}

/// Removing something needs the version the user saw, so that nothing newer is
/// lost unseen.
async fn removed_only_as_seen(desk: &Desk, path: &str, old: &Value, now: &Value) {
    assert_eq!(desk.delete(path).await.status, StatusCode::BAD_REQUEST);
    let based = |at: &Value| format!("{path}?based_on={}", at.as_str().unwrap());
    assert_eq!(desk.delete(&based(old)).await.status, StatusCode::CONFLICT);
    let removed = desk.delete(&based(now)).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn an_employer_that_is_gone_is_asked_about_once() {
    let desk = Desk::new();
    *desk.services.min_interval.lock().unwrap() = Duration::from_hours(1);
    desk.board(
        "greenhouse:acme",
        Err(SourceError::NotFound {
            board: "greenhouse:acme".into(),
        }),
    );
    for _ in 0..2 {
        let refused = desk
            .post("/api/boards", json!({ "url": "greenhouse:acme" }))
            .await;
        assert_eq!(refused.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(desk.services.board_reads.lock().unwrap().len(), 1);
    assert_eq!(desk.get("/api/boards").await.json(), json!([]));
}

#[tokio::test]
async fn a_description_is_not_asked_for_again_at_once() {
    let desk = Desk::new();
    *desk.services.min_interval.lock().unwrap() = Duration::from_hours(1);
    let listed = Posting {
        description: String::new(),
        ..posting("1", "Nurse")
    };
    desk.board("greenhouse:acme", Ok(board_read(&[listed], true)));
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let id = desk.get("/api/jobs").await.json()["items"][0]["id"].clone();
    let path = format!("/api/jobs/{id}");
    desk.get(&path).await;
    let text = Ok(Some("You must know Excel.".into()));
    desk.services
        .descriptions
        .lock()
        .unwrap()
        .insert("1".into(), text);
    let job = desk.get(&path).await.json();
    assert_eq!(job["description"], "", "its service was not asked");
    let error = job["description_error"].as_str().unwrap();
    assert!(error.contains("so soon"));
}

#[tokio::test]
async fn an_employer_that_is_gone_is_not_followed() {
    let desk = Desk::new();
    let gone = || SourceError::NotFound {
        board: "greenhouse:acme".into(),
    };
    desk.board("greenhouse:acme", Err(gone()));
    let refused = desk
        .post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND);
    assert!(refused.error().contains("not there any more"));
    assert_eq!(desk.get("/api/boards").await.json(), json!([]));

    // One that was followed before stays, and says what is wrong.
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    desk.board("greenhouse:acme", Err(gone()));
    desk.post("/api/refresh", json!({})).await;
    assert_eq!(
        finished(&desk).await["failures"].as_array().unwrap().len(),
        1
    );
    let boards = desk.get("/api/boards").await.json();
    assert!(
        boards[0]["error"]
            .as_str()
            .unwrap()
            .contains("closed or moved")
    );
}

#[tokio::test]
async fn the_jobs_of_a_removed_employer_stay_closed_when_it_is_gone() {
    let desk = Desk::new();
    let add = || desk.post("/api/boards", json!({ "url": "greenhouse:acme" }));
    let open = async || desk.get("/api/jobs").await.json()["total"].clone();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    add().await;
    assert_eq!(open().await, 1);
    desk.delete("/api/boards/greenhouse:acme").await;
    assert_eq!(open().await, 0);

    desk.board(
        "greenhouse:acme",
        Err(SourceError::NotFound {
            board: "greenhouse:acme".into(),
        }),
    );
    assert_eq!(add().await.status, StatusCode::NOT_FOUND);
    assert_eq!(open().await, 0);
    // The second time, it is too soon to ask again.
    *desk.services.min_interval.lock().unwrap() = Duration::from_hours(6);
    assert_eq!(add().await.status, StatusCode::NOT_FOUND);
    assert_eq!(open().await, 0);

    // When the page is back, so are its jobs.
    *desk.services.min_interval.lock().unwrap() = Duration::ZERO;
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    add().await;
    assert_eq!(open().await, 1);
}

#[tokio::test]
async fn a_kept_job_stays_open_when_following_its_employer_fails() {
    let desk = Desk::new();
    let postings = [posting("1", "Nurse"), posting("2", "Cook")];
    desk.app
        .with_store(move |store| {
            let now = Timestamp::now();
            store.record_unwatched("greenhouse:acme", &postings, true, None, now)?;
            store.add_job(&postings[0], now)
        })
        .await
        .unwrap();
    let open = async || names(&desk.get("/api/jobs").await.json()["items"], "title");
    assert_eq!(open().await, ["Nurse"]);
    desk.board(
        "greenhouse:acme",
        Err(SourceError::NotFound {
            board: "greenhouse:acme".into(),
        }),
    );
    let added = desk.post("/api/boards", json!({ "url": "greenhouse:acme" }));
    assert_eq!(added.await.status, StatusCode::NOT_FOUND);
    assert_eq!(open().await, ["Nurse"]);
    assert_eq!(desk.get("/api/boards").await.json(), json!([]));
}

#[tokio::test]
async fn a_board_without_jobs_raises_a_question_and_closes_nothing() {
    let desk = Desk::new();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let nothing = BoardRead {
        problem: Some(SourceError::NoJobsListed {
            host: "boards.example".into(),
        }),
        ..board_read(&[], false)
    };
    desk.board("greenhouse:acme", Ok(nothing));
    desk.post("/api/refresh", json!({})).await;
    assert_eq!(finished(&desk).await["failures"], json!([]));
    let board = desk.get("/api/boards").await.json()[0].clone();
    assert_eq!(
        (&board["error"], &board["open_jobs"]),
        (&json!(null), &json!(1))
    );
    assert!(
        board["question"]
            .as_str()
            .unwrap()
            .contains("link may be wrong")
    );
}

#[tokio::test]
async fn a_feed_that_fails_partway_is_shown_as_failed() {
    let desk = Desk::new();
    let read = BoardRead {
        problem: Some(board_failed()),
        ..board_read(&[], false)
    };
    desk.board("remotive", Ok(read));
    desk.post("/api/boards", json!({ "url": "remotive" })).await;
    let board = desk.get("/api/boards").await.json()[0].clone();
    assert_eq!(board["error"], BOARD_FAILED);
}

#[tokio::test]
async fn links_to_known_sites_that_cannot_be_read_say_why() {
    let desk = Desk::new();
    for (url, word) in [
        ("https://acme.wd5.myworkdayjobs.com/x", "Workday"),
        ("https://acme.jobs.personio.com", "Personio"),
        (
            "https://jobs.smartrecruiters.com/sr-jobs/search",
            "does not name an employer",
        ),
        ("https://news.example/acme", "cannot read this site"),
    ] {
        for path in ["/api/boards", "/api/jobs"] {
            let refused = desk.post(path, json!({ "url": url })).await.error();
            assert!(
                refused.contains(word) && refused.contains("paste"),
                "{refused}"
            );
        }
    }
}

#[tokio::test]
async fn employers_are_found_by_name() {
    let desk = Desk::new();
    let found = desk.get("/api/employers?query=khan+academy").await.json();
    assert_eq!(found[0]["board"], "greenhouse:khanacademy");
    assert_eq!(desk.get("/api/employers?query=").await.json(), json!([]));
}

#[tokio::test]
async fn jobs_are_found_by_place_and_unclear_ones_stay_visible() {
    let desk = Desk::new();
    let at = |id: &str, location: &str| Posting {
        location: location.into(),
        ..posting(id, id)
    };
    let postings = [
        at("leeds", "Leeds, United Kingdom"),
        at("uk", "United Kingdom"),
        at("unsaid", ""),
        at("paris", "Paris, France"),
    ];
    desk.app
        .with_store(move |store| {
            store.record_board("greenhouse:acme", &postings, true, Timestamp::now())
        })
        .await
        .unwrap();
    let find = async |place: &str| desk.get(&format!("/api/jobs?place={place}")).await.json();
    let page = find("Leeds").await;
    assert_eq!(names(&page["items"], "title"), ["leeds", "unsaid", "uk"]);
    let unclear: Vec<_> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|job| &job["location_unclear"])
        .collect();
    assert_eq!(unclear, [&json!(false), &json!(true), &json!(true)]);
    assert_eq!(
        (&page["total"], &page["unclear"], &page["place_unknown"]),
        (&json!(3), &json!(2), &json!(false))
    );
    assert_eq!(find("France").await["total"], 2);

    let unknown = find("Qwertyville").await;
    assert_eq!(
        (&unknown["total"], &unknown["place_unknown"]),
        (&json!(4), &json!(true))
    );
    assert_eq!(find("").await["place_unknown"], false);
}

/// Remotive and others say in a field of its own that the work is remote.
#[tokio::test]
async fn remote_jobs_are_found_by_the_workplace_too() {
    let desk = Desk::new();
    let at = |id: &str, location: &str, workplace: Option<Workplace>| Posting {
        location: location.into(),
        workplace,
        ..posting(id, id)
    };
    let remote = Some(Workplace::Remote);
    let postings = [
        at("usa", "USA", remote),
        at("europe", "Europe", remote),
        at("berlin", "Berlin", remote),
        at("office", "Berlin", None),
        at("leeds", "Leeds", Some(Workplace::OnSite)),
    ];
    desk.app
        .with_store(move |store| {
            store.record_board("greenhouse:acme", &postings, true, Timestamp::now())
        })
        .await
        .unwrap();
    for (place, found) in [
        ("remote", vec!["berlin", "europe", "usa"]),
        ("Remote, US", vec!["usa"]),
        ("Remote, Germany", vec!["berlin", "europe"]),
        ("Germany", vec!["berlin", "europe", "office"]),
    ] {
        let path = format!("/api/jobs?place={}", place.replace(' ', "+"));
        let page = desk.get(&path).await.json();
        let mut titles = names(&page["items"], "title");
        titles.sort_unstable();
        assert_eq!(titles, found, "{place}");
        assert_eq!(page["unclear"], 0, "{place}");
    }
}

/// What the place filter leaves out is counted, and can be looked at.
#[tokio::test]
async fn jobs_in_other_places_are_counted_and_shown_when_asked_for() {
    let desk = Desk::new();
    let at = |id: &str, location: &str| Posting {
        location: location.into(),
        workplace: None,
        ..posting(id, id)
    };
    let postings = [
        at("leeds", "Leeds, UK"),
        at("unclear", ""),
        at("paris", "Paris, France"),
    ];
    desk.board("greenhouse:acme", Ok(board_read(&postings, true)));
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let page = desk.get("/api/jobs?place=Leeds").await.json();
    assert_eq!((&page["total"], &page["elsewhere"]), (&json!(2), &json!(1)));
    let page = desk
        .get("/api/jobs?place=Leeds&elsewhere=true")
        .await
        .json();
    assert_eq!((&page["total"], &page["elsewhere"]), (&json!(3), &json!(1)));
    assert_eq!(
        names(&page["items"], "title"),
        ["leeds", "unclear", "paris"]
    );
    assert_eq!(page["items"][2]["other_place"], true);
    assert_eq!(page["items"][1]["other_place"], false);
    let page = desk.get("/api/jobs").await.json();
    assert_eq!((&page["total"], &page["elsewhere"]), (&json!(3), &json!(0)));
}

#[tokio::test]
async fn hybrid_work_is_never_surely_remote() {
    let desk = Desk::new();
    let at = |id: &str, location: &str, workplace: Workplace| Posting {
        location: location.into(),
        workplace: Some(workplace),
        ..posting(id, id)
    };
    let postings = [
        at("leeds", "Hybrid Remote - Leeds, UK", Workplace::Hybrid),
        at("uk", "Hybrid Remote - UK", Workplace::Hybrid),
        at("office", "Remote or Leeds", Workplace::OnSite),
    ];
    desk.app
        .with_store(move |store| {
            store.record_board("greenhouse:acme", &postings, true, Timestamp::now())
        })
        .await
        .unwrap();
    for (place, total, unclear) in [("remote", 3, 3), ("Edinburgh", 3, 3), ("Leeds", 3, 1)] {
        let page = desk.get(&format!("/api/jobs?place={place}")).await.json();
        assert_eq!(
            (&page["total"], &page["unclear"]),
            (&json!(total), &json!(unclear)),
            "{place}"
        );
    }
}

/// What the user pasted is never dropped for a job that only has the same link.
#[tokio::test]
async fn a_pasted_text_is_kept_next_to_the_job_of_a_board() {
    let desk = Desk::new();
    let postings = [posting("1", "Nurse"), posting("2", "Cook")];
    desk.board("greenhouse:acme", Ok(board_read(&postings, true)));
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let mine = |text: &str| {
        json!({
            "url": "https://boards.example/acme/1", "title": "Nurse", "company": "Acme",
            "text": text,
        })
    };
    let same = desk
        .post("/api/jobs", mine("Work as a Nurse."))
        .await
        .json();
    assert_eq!(
        (&same["is_new"], &same["job"]["added_by_user"]),
        (&json!(false), &json!(false))
    );

    let added = desk.post("/api/jobs", mine("My own notes.")).await.json();
    assert_eq!(added["is_new"], true);
    let job = &added["job"];
    assert_eq!(job["description"], "My own notes.");
    let mut placed = mine("Work as a Nurse.");
    placed["location"] = "York".into();
    let placed = desk.post("/api/jobs", placed).await;
    assert_eq!(
        placed.status,
        StatusCode::CONFLICT,
        "another text and place"
    );

    // Removing it and pressing Undo brings the text back.
    let path = format!(
        "/api/jobs/{}?based_on={}",
        job["id"],
        job["described_at"].as_str().unwrap()
    );
    assert_eq!(desk.delete(&path).await.status, StatusCode::NO_CONTENT);
    for text in ["My own notes.", "Work as a Nurse."] {
        let mut undo = mine(text);
        undo["must_be_new"] = true.into();
        let back = desk.post("/api/jobs", undo).await.json();
        assert_eq!(back["is_new"], true, "{text}");
        assert_eq!(back["job"]["description"], text);
    }
}

#[tokio::test]
async fn an_old_description_is_fetched_again_and_kept_when_that_fails() {
    let desk = Desk::new();
    let listed = Posting {
        description: String::new(),
        ..posting("1", "Nurse")
    };
    let id = desk
        .app
        .with_store(move |store| {
            let ago = |days: i64| Timestamp::now() - jiff::SignedDuration::from_hours(24 * days);
            let (job, _) = store.add_job(&listed, ago(20))?;
            store.set_description(job.id, "Old text", ago(8))?;
            Ok(job.id)
        })
        .await
        .unwrap();
    let path = format!("/api/jobs/{id}");
    let describe = |answer| {
        let mut descriptions = desk.services.descriptions.lock().unwrap();
        descriptions.insert("1".into(), answer);
    };
    describe(Err(board_failed()));
    let job = desk.get(&path).await.json();
    assert_eq!(job["description"], "Old text");
    assert_eq!(job["description_error"], BOARD_FAILED);
    describe(Ok(Some("New text".into())));
    assert_eq!(desk.get(&path).await.json()["description"], "New text");
    describe(Err(board_failed())); // It is fetched once a week.
    assert_eq!(
        desk.get(&path).await.json()["description_error"],
        json!(null)
    );
}

// People

fn person(name: &str, company: &str) -> Value {
    json!({
        "name": name, "company": company, "role": "", "known_from": "School",
        "contact": "ana@mail.example", "notes": "",
    })
}

#[tokio::test]
async fn people_can_be_added_changed_found_and_removed() {
    let desk = Desk::new();
    let added = desk.post("/api/people", person("Ana", "Acme Ltd")).await;
    assert_eq!(added.status, StatusCode::CREATED);
    let ana = added.json();
    assert_eq!(
        desk.get("/api/people?company=ACME").await.json(),
        json!([ana])
    );
    assert_eq!(
        desk.get("/api/people?company=Globex").await.json(),
        json!([])
    );

    let path = format!("/api/people/{}", ana["id"]);
    let mut change = person("Ana Ruiz", "Acme");
    change["based_on"] = ana["updated_at"].clone();
    assert_eq!(
        desk.put(&path, change.clone()).await.json()["name"],
        "Ana Ruiz"
    );
    change["name"] = "From an old page".into();
    assert_eq!(desk.put(&path, change).await.status, StatusCode::CONFLICT);
    for bad in [person("Ana", "Acme"), json!({ "name": "Ana" })] {
        let refused = desk.put(&path, bad).await;
        assert_eq!(
            refused.status,
            StatusCode::BAD_REQUEST,
            "nothing is left out quietly"
        );
    }
    assert_eq!(
        names(&desk.get("/api/people").await.json(), "name"),
        ["Ana Ruiz"]
    );
    let now = desk.get("/api/people").await.json()[0]["updated_at"].clone();
    removed_only_as_seen(&desk, &path, &json!("2026-01-01T00:00:00Z"), &now).await;
    let again = format!("{path}?based_on={}", now.as_str().unwrap());
    assert_eq!(desk.delete(&again).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn asking_for_a_referral_is_remembered_and_mentioned_once() {
    let desk = Desk::new();
    let person = desk.post("/api/people", person("Ana", "Acme")).await.json()["id"].clone();
    let id = desk
        .post("/api/applications", application("Acme", "applied"))
        .await
        .json()["id"]
        .clone();
    let path = format!("/api/applications/{id}/people/{person}");
    let linked = desk.put(&path, json!({})).await.json();
    assert_eq!(
        linked["links"],
        json!([{ "application_id": id, "asked_on": null, "reminder_on": null }])
    );

    let week_ago = jiff::ZonedDateTime::now().date().yesterday().unwrap();
    let week_ago = week_ago.checked_sub(jiff::Span::new().days(7)).unwrap();
    let asked = json!({ "asked_on": week_ago });
    desk.put(&format!("{path}/asked"), asked).await;
    let unsaid = desk.put(&format!("{path}/asked"), json!({})).await;
    assert_eq!(
        unsaid.status,
        StatusCode::BAD_REQUEST,
        "it must not erase the date"
    );
    desk.put(&path, json!({})).await;
    let follow_ups = async || desk.get("/api/overview").await.json()["follow_ups"].clone();
    assert_eq!(names(&follow_ups().await, "name"), ["Ana"]);
    let done = desk.post(&format!("{path}/followed-up"), json!({})).await;
    assert_eq!(done.status, StatusCode::NO_CONTENT);
    assert_eq!(follow_ups().await, json!([]));
    assert_eq!(
        desk.delete(&path).await.status,
        StatusCode::BAD_REQUEST,
        "it needs the version the user saw"
    );
    let seen = desk.get("/api/people").await.json()[0]["updated_at"].clone();
    let path = format!("{path}?based_on={}", seen.as_str().unwrap());
    assert_eq!(desk.delete(&path).await.status, StatusCode::NO_CONTENT);
    let missing = desk.put("/api/applications/99/people/1", json!({})).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

// Importing

const TRACKER: &str = "\u{feff}Company;Job Title;Status;Date Applied;Source;Salary;Link\r\n\
    Acme;Nurse;Phone screen;25/12/2026;LinkedIn;£30,000;acme.example/jobs/1\r\n\
    Globex;Cook;Ghosted;03/04/2026;Referral;;\r\n\
    ;Clerk;Applied;01/02/2026;;;\r\n\
    ;;;;;;\r\n\
    Initech;\"Clerk; night shift\";Applied;soon;Careers page;;see email\r\n\
    ACME Ltd;nurse;Applied;26/12/2026;;;\r\n";

#[tokio::test]
async fn an_import_shows_everything_before_it_happens() {
    let desk = Desk::new();
    let mut request = json!({ "file_name": "jobs.csv", "text": TRACKER });
    let preview = desk
        .post("/api/import/preview", request.clone())
        .await
        .json();
    assert_eq!(
        names(&preview["columns"], "field"),
        [
            "company",
            "role",
            "stage",
            "applied_on",
            "found_through",
            "notes",
            "url"
        ]
    );
    assert_eq!(preview["date_order"], "day_first");
    assert_eq!(preview["date_order_needed"], false);
    assert_eq!(
        (&preview["to_add"], &preview["to_skip"]),
        (&json!(3), &json!(2))
    );
    let skipped: Vec<_> = preview["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| !row["skipped"].is_null())
        .map(|row| {
            (
                row["line"].as_u64().unwrap(),
                row["skipped"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        skipped,
        [(4, "It has no company."), (7, "Looks like line 2.")]
    );
    assert!(preview["blocked"].as_str().unwrap().contains("stage"));
    let refused = desk.post("/api/import", request.clone()).await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    assert_eq!(desk.get("/api/applications").await.json(), json!([]));

    request["stages"] = json!({ "ghosted": "rejected" });
    let done = desk.post("/api/import", request.clone()).await.json();
    assert_eq!(done["added"], 3);
    let applications = desk.get("/api/applications").await.json();
    let find = |company: &str| {
        let all = applications.as_array().unwrap();
        all.iter()
            .find(|a| a["company"] == company)
            .unwrap()
            .clone()
    };
    let acme = find("Acme");
    assert_eq!(acme["stage"], "interview");
    assert_eq!(acme["applied_on"], "2026-12-25");
    assert_eq!(acme["url"], "https://acme.example/jobs/1");
    assert_eq!(acme["found_through"], "job_board");
    assert_eq!(
        acme["notes"],
        "Status: Phone screen\nSource: LinkedIn\nSalary: £30,000"
    );
    assert_eq!(find("Globex")["applied_on"], "2026-04-03");
    assert_eq!(find("Globex")["notes"], "Status: Ghosted");
    let initech = find("Initech");
    assert_eq!(initech["role"], "Clerk; night shift");
    assert_eq!(
        initech["notes"], "Date Applied: soon\nSource: Careers page\nLink: see email",
        "what cannot be read is kept"
    );

    let again = desk
        .post("/api/import/preview", request.clone())
        .await
        .json();
    assert_eq!(again["to_add"], 0);
    assert!(again["blocked"].as_str().unwrap().contains("nothing new"));
    let last = desk.get("/api/import").await.json();
    assert_eq!(
        (&last["file_name"], &last["applications"]),
        (&json!("jobs.csv"), &json!(3))
    );
    let undone = desk
        .delete(&format!("/api/import/{}", last["id"]))
        .await
        .json();
    assert_eq!(undone, json!({ "removed": 3, "kept": 0 }));
    assert_eq!(desk.get("/api/applications").await.json(), json!([]));
    assert_eq!(desk.get("/api/import").await.json(), json!(null));
}

#[tokio::test]
async fn an_import_can_be_corrected_and_asks_about_unclear_dates() {
    let desk = Desk::new();
    let text = "Where,What,When\nAcme,Nurse,03/04/2026\n";
    let mut request = json!({ "file_name": "a.csv", "text": text });
    let preview = async |request: &Value| {
        desk.post("/api/import/preview", request.clone())
            .await
            .json()
    };
    let blocked = async |request: &Value| {
        let blocked = preview(request).await["blocked"].clone();
        blocked.as_str().unwrap_or_default().to_owned()
    };
    assert!(blocked(&request).await.contains("first row"));
    request["has_names"] = true.into();
    assert!(blocked(&request).await.contains("company"));
    request["columns"] = json!(["company", "role", "applied_on"]);
    let unclear = preview(&request).await;
    assert_eq!(unclear["date_order_needed"], true);
    assert!(
        unclear["blocked"]
            .as_str()
            .unwrap()
            .contains("day or the month")
    );
    request["date_order"] = "month_first".into();
    let clear = preview(&request).await;
    assert_eq!(clear["blocked"], json!(null));
    assert_eq!(clear["rows"][0]["applied_on"], "2026-03-04");
    // Without names, the first row is an application too.
    let mut unnamed = request.clone();
    unnamed["has_names"] = false.into();
    let all = preview(&unnamed).await;
    assert_eq!(
        names(&all["columns"], "name"),
        ["Column 1", "Column 2", "Column 3"]
    );
    assert_eq!(all["rows"][0]["company"], "Where");
    assert_eq!(all["to_add"], 2);
    for columns in [json!(["company"]), json!(["company", "company", "role"])] {
        request["columns"] = columns;
        let refused = desk.post("/api/import/preview", request.clone()).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    }
    let loose = json!({ "file_name": "a.csv", "text": "Company,Role\nA,B\nC,\"D\nE,F\n" });
    let refused = desk.post("/api/import/preview", loose).await;
    assert!(
        refused.error().starts_with("On line 3 "),
        "{}",
        refused.error()
    );
    for text in ["", "Company,Role\n", "\n\n"] {
        let empty = json!({ "file_name": "a.csv", "text": text });
        let refused = desk.post("/api/import/preview", empty).await;
        assert!(refused.error().contains("no applications"), "{text:?}");
    }
}

#[tokio::test]
async fn jobhelms_own_export_can_be_imported() {
    let desk = Desk::new();
    let mut original = application("=Acme", "interview");
    original["notes"] = "-Two\nlines, \"quoted\"".into();
    original["applied_on"] = "2026-06-01".into();
    original["found_through"] = "referral".into();
    desk.post("/api/applications", original).await;
    let before = desk.get("/api/applications").await.json()[0].clone();
    let text = desk.get("/api/export").await.text();
    desk.delete(&format!(
        "/api/applications/{}?updated_at={}",
        before["id"],
        before["updated_at"].as_str().unwrap()
    ))
    .await;
    let request = json!({ "file_name": "export.csv", "text": text });
    let done = desk.post("/api/import", request).await;
    assert_eq!(done.json()["added"], 1);
    let after = desk.get("/api/applications").await.json()[0].clone();
    for field in [
        "company",
        "role",
        "stage",
        "applied_on",
        "notes",
        "found_through",
        "url",
    ] {
        assert_eq!(after[field], before[field], "{field}");
    }
}

#[tokio::test]
async fn an_export_is_known_after_a_column_was_added_and_moved() {
    let desk = Desk::new();
    desk.post("/api/applications", application("=Acme", "interview"))
        .await;
    let text = desk.get("/api/export").await.text();
    let mut rows = csv::Reader::from_reader(text.as_bytes());
    let mut changed = csv::Writer::from_writer(Vec::new());
    let moved = |row: &csv::StringRecord, mine: &str| -> Vec<String> {
        let mut cells: Vec<String> = row.iter().map(str::to_owned).collect();
        cells.swap(0, 1);
        cells.push(mine.to_owned());
        cells
    };
    let names = rows.headers().unwrap().clone();
    changed.write_record(moved(&names, "Mine")).unwrap();
    for row in rows.records() {
        changed
            .write_record(moved(&row.unwrap(), "'=mine"))
            .unwrap();
    }
    let text = String::from_utf8(changed.into_inner().unwrap()).unwrap();
    let request = json!({ "file_name": "export.csv", "text": text });
    let seen = desk.post("/api/import/preview", request).await.json();
    assert_eq!(seen["rows"][0]["company"], "=Acme");
    assert!(
        seen["rows"][0]["notes"]
            .as_str()
            .unwrap()
            .contains("'=mine")
    );
}

#[tokio::test]
async fn a_short_year_from_long_ago_is_questioned_and_kept() {
    let desk = Desk::new();
    let text = "Company,Role,Applied\nAcme,Nurse,26-03-04\nBeta,Cook,4 Mar 26\n";
    let request = json!({ "file_name": "a.csv", "text": text });
    let seen = desk.post("/api/import/preview", request).await.json();
    let (old, new) = (&seen["rows"][0], &seen["rows"][1]);
    assert!(old["remarks"][0].as_str().unwrap().contains("2004-03-26"));
    assert!(old["notes"].as_str().unwrap().contains("26-03-04"));
    assert_eq!(
        (&new["applied_on"], &new["remarks"]),
        (&json!("2026-03-04"), &json!([]))
    );
}

// Backups

#[tokio::test]
async fn a_backup_can_be_downloaded_looked_into_and_restored() {
    let desk = Desk::new();
    desk.post("/api/applications", application("Then", "applied"))
        .await;
    let backup = desk.get("/api/backup").await;
    assert_eq!(backup.status, StatusCode::OK);
    assert!(
        backup
            .header(header::CONTENT_DISPOSITION)
            .contains("jobhelm-backup-")
    );
    desk.post("/api/applications", application("Now", "applied"))
        .await;

    let send = async |path: &str, content: Vec<u8>| {
        let request = common::change(Method::POST, path)
            .body(content.into())
            .unwrap();
        desk.send(request).await
    };
    let summary = send("/api/restore/check", backup.body.clone()).await.json();
    assert_eq!(summary["applications"], 1);
    assert_eq!(
        desk.get("/api/applications")
            .await
            .json()
            .as_array()
            .unwrap()
            .len(),
        2
    );

    for bad in [
        b"Dear Sam".to_vec(),
        Vec::new(),
        backup.body[..9000].to_vec(),
    ] {
        for path in ["/api/restore/check", "/api/restore"] {
            let refused = send(path, bad.clone()).await;
            assert_eq!(refused.status, StatusCode::BAD_REQUEST);
            assert!(refused.error().contains("Nothing was changed"));
        }
    }
    assert_eq!(
        desk.get("/api/applications")
            .await
            .json()
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let done = send("/api/restore", backup.body).await.json();
    assert_eq!(done["now"], summary);
    let applications = desk.get("/api/applications").await.json();
    assert_eq!(names(&applications, "company"), ["Then"]);
    let previous = std::path::Path::new(done["previous"].as_str().unwrap());
    let kept = jobhelm_core::Store::open(previous).unwrap();
    assert_eq!(kept.applications().unwrap().len(), 2);
    let left: Vec<_> = std::fs::read_dir(desk.folder.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with('.'))
        .collect();
    assert_eq!(left, Vec::<String>::new(), "nothing is left lying around");
}

#[tokio::test]
async fn the_licenses_are_shown() {
    let text = Desk::new().get("/api/licenses").await.text();
    for notice in [
        "CC BY 4.0",
        "GeoNames",
        "## Word list",
        "## react 19",
        "SIL OPEN FONT LICENSE",
        "## The Rust standard library",
    ] {
        assert!(text.contains(notice), "{notice}");
    }
}

#[tokio::test]
async fn questions_and_their_answers_stay_with_a_cv() {
    let desk = Desk::new();
    let sets = desk.get("/api/cv/questions").await.json();
    let question = sets[0]["questions"][0]["ask"].clone();
    let cv = desk.post("/api/cvs", json!({ "text": CV })).await.json();
    let path = format!("/api/cvs/{}/answers", cv["id"]);
    let mut change = json!({ "question": question, "answer": "Fewer falls", "based_on": null });
    let kept = desk.put(&path, change.clone()).await.json();
    assert_eq!(desk.get(&path).await.json(), json!([kept]));
    assert_eq!(
        desk.put(&path, change.clone()).await.status,
        StatusCode::CONFLICT
    );
    change.as_object_mut().unwrap().remove("based_on");
    assert_eq!(
        desk.put(&path, change).await.status,
        StatusCode::BAD_REQUEST
    );
    let after = desk.get(&format!("/api/cvs/{}", cv["id"])).await.json();
    assert_eq!(after["text"], cv["text"], "nothing is added to the CV");
    assert_eq!(after["updated_at"], cv["updated_at"]);
}

#[tokio::test]
async fn a_word_can_be_called_right_and_wrong_again() {
    let desk = Desk::new();
    // A CV with very little text is not checked for spelling.
    let more = "- Helped people in a busy shop, and trained the new staff in it
"
    .repeat(12);
    let bullet = "- Cared for patients on night shifts
";
    let text = CV.replace(
        bullet,
        &format!(
            "{bullet}- Served 80 custoemrs a day
{more}"
        ),
    );
    desk.post("/api/cvs", json!({ "text": text })).await;
    let asked = async || {
        let review = desk.post("/api/cv/review", json!({})).await.json();
        let findings = review["findings"].as_array().unwrap().clone();
        findings
            .iter()
            .flat_map(|finding| finding["words"].as_array().unwrap().clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(asked().await, ["custoemrs"]);
    let accepted = desk
        .post("/api/cv/words", json!({ "word": "Custoemrs" }))
        .await;
    assert_eq!(accepted.status, StatusCode::NO_CONTENT);
    assert_eq!(asked().await, Vec::<Value>::new());
    assert_eq!(desk.get("/api/cv/words").await.json(), json!(["custoemrs"]));
    let two = desk
        .post("/api/cv/words", json!({ "word": "two words" }))
        .await;
    assert_eq!(two.status, StatusCode::BAD_REQUEST);
    desk.delete("/api/cv/words/custoemrs").await;
    assert_eq!(asked().await, ["custoemrs"]);
}

#[tokio::test]
async fn quitting_asks_first_when_something_is_running() {
    let desk = Desk::new();
    desk.board("greenhouse:acme", Ok(board_read(&[], true)));
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let gate: &Semaphore = &desk.services.gate;
    gate.forget_permits(gate.available_permits());
    desk.post("/api/refresh", json!({})).await;
    let busy = desk.post("/api/quit", json!({})).await;
    assert_eq!(busy.status, StatusCode::CONFLICT);
    assert!(busy.error().contains("still checking your job boards"));
    let waiting = tokio::time::timeout(Duration::from_millis(20), desk.app.until_quit());
    assert!(waiting.await.is_err(), "it has not quit");

    let stopped = desk.post("/api/quit", json!({ "anyway": true })).await;
    assert_eq!(stopped.status, StatusCode::NO_CONTENT);
    desk.app.until_quit().await;
}

#[tokio::test]
async fn the_server_ends_after_quitting() {
    let desk = Desk::new();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let serving = tokio::spawn(server::serve(
        listener,
        desk.router.clone(),
        desk.app.clone(),
    ));
    desk.post("/api/quit", json!({})).await;
    let ended = tokio::time::timeout(Duration::from_secs(5), serving).await;
    ended.unwrap().unwrap().unwrap();
}

#[tokio::test]
async fn following_an_employer_goes_on_when_the_page_is_reloaded() {
    let desk = Desk::new();
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    let gate: &Semaphore = &desk.services.gate;
    let permits = gate.available_permits();
    gate.forget_permits(permits);
    let request = desk.post("/api/boards", json!({ "url": "greenhouse:acme" }));
    // The browser goes away while the board is being read.
    let gone = tokio::time::timeout(Duration::from_millis(50), request).await;
    assert!(gone.is_err());
    gate.add_permits(permits);
    for _ in 0..200 {
        if desk.get("/api/jobs").await.json()["total"] == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the read was dropped halfway");
}

#[tokio::test]
async fn a_job_its_employer_closed_is_marked_and_its_board_stays() {
    let desk = Desk::new();
    let listed = Posting {
        description: String::new(),
        ..posting("1", "Nurse")
    };
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[listed, posting("2", "Cook")], true)),
    );
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    desk.services
        .descriptions
        .lock()
        .unwrap()
        .insert("1".into(), Err(SourceError::JobClosed));
    let all = desk.get("/api/jobs").await.json();
    let nurse = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|job| job["title"] == "Nurse");
    let path = format!("/api/jobs/{}", nurse.unwrap()["id"]);
    let job = desk.get(&path).await.json();
    assert!(job["closed_at"].is_string());
    let error = job["description_error"].as_str().unwrap();
    assert!(error.contains("no longer listed"), "{error}");
    let left = desk.get("/api/jobs").await.json();
    assert_eq!(names(&left["items"], "title"), ["Cook"]);
    let boards = desk.get("/api/boards").await.json();
    assert_eq!(boards[0]["error"], json!(null));
    assert_eq!(boards[0]["open_jobs"], 1);
}

#[tokio::test]
async fn a_sign_in_that_stops_working_says_how_to_go_on() {
    for (address, words) in [
        ("sam@gmail.com", "Changing your Google password"),
        ("sam@icloud.com", "Changing your Apple password"),
    ] {
        let desk = Desk::new();
        let account = json!({ "address": address, "password": PASSWORD });
        desk.post("/api/mail/accounts", account).await;
        let refused = || MailError::SignIn {
            host: "imap.mail.example".into(),
        };
        let sync = async || {
            let status = desk.post("/api/mail/sync", json!({})).await.json();
            status["failures"][0]["error"].as_str().unwrap().to_owned()
        };
        *desk.services.mail.lock().unwrap() = Err(refused());
        assert!(!sync().await.contains(words), "it never worked");
        *desk.services.mail.lock().unwrap() = Ok(vec![folder("INBOX", vec![], Some(7))]);
        desk.post("/api/mail/sync", json!({})).await;
        *desk.services.mail.lock().unwrap() = Err(refused());
        for _ in 0..2 {
            assert!(sync().await.contains(words));
        }
    }
}

#[tokio::test]
async fn a_cv_is_not_compared_with_a_job_that_has_no_description() {
    let desk = Desk::new();
    let bare = Posting {
        description: String::new(),
        ..posting("1", "Senior Java Developer")
    };
    desk.board("greenhouse:acme", Ok(board_read(&[bare], true)));
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    desk.post("/api/cvs", json!({ "text": format!("{CV}, Java") }))
        .await;
    let id = desk.get("/api/jobs").await.json()["items"][0]["id"].clone();
    let refused = desk.post("/api/cv/review", json!({ "job_id": id })).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(refused.error().contains("copy its text"));
}

#[tokio::test]
async fn a_feed_that_is_followed_again_shows_all_its_jobs() {
    let desk = Desk::new();
    let feed = |titles: &[&str]| {
        let postings: Vec<Posting> = titles
            .iter()
            .map(|title| Posting {
                source: "remotive".into(),
                url: format!("https://remotive.com/remote-jobs/{title}"),
                ..posting(title, title)
            })
            .collect();
        desk.board("remotive", Ok(board_read(&postings, false)));
    };
    let follow = async || desk.post("/api/boards", json!({ "url": "remotive" })).await;
    feed(&["a", "b"]);
    follow().await;
    desk.delete("/api/boards/remotive").await;
    feed(&["b", "c"]);
    let link = json!({ "url": "https://remotive.com/remote-jobs/c" });
    assert_eq!(desk.post("/api/jobs", link).await.json()["is_new"], true);
    follow().await;
    let mut shown = names(&desk.get("/api/jobs").await.json()["items"], "title");
    shown.sort();
    assert_eq!(shown, ["a", "b", "c"]);
}

#[tokio::test]
async fn a_service_that_asks_for_a_long_pause_gets_it() {
    let refusal = || SourceError::RateLimited {
        host: "boards.example".into(),
        retry_after: Some(Duration::from_hours(5)),
    };
    // The refusal can be the whole answer, or come after the first page.
    let partly = BoardRead {
        problem: Some(refusal()),
        ..board_read(&[posting("1", "Nurse")], false)
    };
    for answer in [Err(refusal()), Ok(partly)] {
        let desk = Desk::new();
        desk.board("greenhouse:acme", answer);
        let board = desk.post("/api/boards", json!({ "url": "greenhouse:acme" }));
        let next = board.await.json()["next_read"].clone();
        let next: Timestamp = next.as_str().unwrap().parse().unwrap();
        let wait = next.duration_since(Timestamp::now()).as_hours();
        assert!((4..=5).contains(&wait), "{wait}");
        desk.post("/api/refresh", json!({})).await;
        assert_eq!(finished(&desk).await["skipped"], 1);
        assert_eq!(desk.services.board_reads.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn a_pause_asked_for_by_one_job_counts_for_its_board() {
    let desk = Desk::new();
    let bare = Posting {
        description: String::new(),
        ..posting("1", "Nurse")
    };
    desk.board("greenhouse:acme", Ok(board_read(&[bare], true)));
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let refusal = SourceError::RateLimited {
        host: "boards.example".into(),
        retry_after: Some(Duration::from_hours(5)),
    };
    desk.services
        .descriptions
        .lock()
        .unwrap()
        .insert("1".into(), Err(refusal));
    let id = desk.get("/api/jobs").await.json()["items"][0]["id"].clone();
    desk.get(&format!("/api/jobs/{id}")).await;
    desk.post("/api/refresh", json!({})).await;
    assert_eq!(finished(&desk).await["skipped"], 1);
}

#[tokio::test]
async fn an_import_keeps_what_was_written_and_says_what_it_did_with_it() {
    let desk = Desk::new();
    let text = "Company,Role,Status,Applied on,Next step date\n\
        Acme,Nurse,\u{2713},2026-03-04 spoke to Anna about shifts,4 May 2026 second interview in Leeds\n\
        Beta,Cook,\u{2717},Mar 4 10:30,\n\
        Gamma, Inc,Driver,Rejected after interview,2026-03-04,\n\
        Delta,Cook,Not accepted,2026-03-04,\n";
    let mut request = json!({ "file_name": "a.csv", "text": text });
    let preview = desk
        .post("/api/import/preview", request.clone())
        .await
        .json();
    let words: Vec<_> = preview["stage_words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|word| (word["word"].as_str().unwrap(), word["stage"].is_null()))
        .collect();
    assert!(words.contains(&("\u{2713}", true)) && words.contains(&("\u{2717}", true)));
    assert!(words.contains(&("Not accepted", true)));
    let rows = preview["rows"].as_array().unwrap();
    assert!(
        rows[0]["notes"]
            .as_str()
            .unwrap()
            .contains("spoke to Anna about shifts")
    );
    assert_eq!(rows[0]["remarks"].as_array().unwrap().len(), 2);
    assert!(
        rows[2]["remarks"][0]
            .as_str()
            .unwrap()
            .contains("more cells")
    );

    request["stages"] = json!({
        "\u{2713}": "offer", "\u{2717}": "rejected", "Driver": "applied", "Not accepted": "rejected",
    });
    desk.post("/api/import", request).await;
    let applications = desk.get("/api/applications").await.json();
    let find = |company: &str| {
        let all = applications.as_array().unwrap();
        let found = all.iter().find(|each| each["company"] == company);
        found.unwrap().clone()
    };
    let acme = find("Acme");
    assert_eq!(acme["stage"], "offer");
    assert_eq!(acme["applied_on"], "2026-03-04");
    assert_eq!(acme["next_action_on"], "2026-05-04");
    assert_eq!(
        acme["notes"],
        "Status: \u{2713}\nApplied on: 2026-03-04 spoke to Anna about shifts\n\
         Next step date: 4 May 2026 second interview in Leeds"
    );
    let beta = find("Beta");
    assert_eq!(beta["stage"], "rejected");
    assert_eq!(beta["applied_on"], json!(null));
    assert_eq!(beta["notes"], "Status: \u{2717}\nApplied on: Mar 4 10:30");
}

#[tokio::test]
async fn a_row_that_looks_like_a_copy_can_be_added_anyway() {
    let desk = Desk::new();
    let text = "Company,Role\nAcme,Nurse\nAcme,Nurse\n";
    let mut request = json!({ "file_name": "a.csv", "text": text });
    let preview = desk
        .post("/api/import/preview", request.clone())
        .await
        .json();
    let copy = &preview["rows"][1];
    assert_eq!(
        (&copy["skipped"], &copy["is_copy"]),
        (&json!("Looks like line 2."), &json!(true))
    );
    request["add_anyway"] = json!([3]);
    let preview = desk
        .post("/api/import/preview", request.clone())
        .await
        .json();
    assert_eq!(preview["to_add"], 2);
    assert_eq!(desk.post("/api/import", request).await.json()["added"], 2);
}

#[tokio::test]
async fn two_jobs_on_one_page_are_two_jobs() {
    let desk = Desk::new();
    let job = |title: &str, text: &str| {
        json!({
            "url": "https://bakery.example/jobs", "title": title, "company": "Bakery", "text": text,
        })
    };
    let cashier = desk
        .post("/api/jobs", job("Cashier", "Work at the till."))
        .await
        .json();
    let mut sent = application("Bakery", "applied");
    sent["job_id"] = cashier["job"]["id"].clone();
    desk.post("/api/applications", sent).await;
    let baker = desk
        .post("/api/jobs", job("Baker", "Bake bread."))
        .await
        .json();
    assert_eq!(baker["is_new"], true);
    let path = format!("/api/jobs/{}", cashier["job"]["id"]);
    let kept = desk.get(&path).await.json();
    assert_eq!(
        (&kept["title"], &kept["description"]),
        (&json!("Cashier"), &json!("Work at the till."))
    );

    // The same job with another text: the user is asked.
    let mut changed = job(" cashier ", "New text.");
    let asked = desk.post("/api/jobs", changed.clone()).await;
    assert_eq!(asked.status, StatusCode::CONFLICT);
    assert!(asked.error().contains("what you applied to"));
    assert_eq!(
        desk.get(&path).await.json()["description"],
        "Work at the till."
    );
    changed["replace"] = true.into();
    assert_eq!(
        desk.post("/api/jobs", changed).await.json()["is_new"],
        false
    );
    assert_eq!(desk.get(&path).await.json()["description"], "New text.");
}

#[tokio::test]
async fn quitting_waits_for_a_backup_that_is_being_brought_back() {
    let desk = Desk::new();
    desk.post("/api/applications", application("Then", "applied"))
        .await;
    let backup = desk.get("/api/backup").await.body;
    desk.post("/api/applications", application("Now", "applied"))
        .await;
    let (sender, receiver) = tokio::sync::mpsc::channel::<Result<Vec<u8>, std::io::Error>>(1);
    let body = futures_util::stream::unfold(receiver, |mut receiver| async {
        receiver.recv().await.map(|part| (part, receiver))
    });
    let request = common::change(Method::POST, "/api/restore")
        .body(axum::body::Body::from_stream(body))
        .unwrap();
    let restoring = desk.send(request);
    let quitting = async {
        // The third part fits only once the first one was taken.
        for part in [0..1000, 1000..2000, 2000..3000] {
            sender.send(Ok(backup[part].to_vec())).await.unwrap();
        }
        let busy = desk.post("/api/quit", json!({})).await;
        assert_eq!(busy.status, StatusCode::CONFLICT);
        assert!(
            busy.error().contains("going back to your backup"),
            "{}",
            busy.error()
        );
        desk.post("/api/quit", json!({ "anyway": true })).await;
        let early = tokio::time::timeout(Duration::from_millis(50), desk.app.until_restored());
        assert!(early.await.is_err(), "it waits for the rest");
        sender.send(Ok(backup[3000..].to_vec())).await.unwrap();
        drop(sender);
        desk.app.until_restored().await;
        let left = desk.app.with_store(|store| store.applications()).await;
        assert_eq!(left.unwrap().len(), 1);
    };
    let (answer, ()) = tokio::join!(restoring, quitting);
    assert_eq!(answer.status, StatusCode::OK);
}

/// A backup of an app in which these settings were written by hand.
async fn forged_backup(settings: &[(&str, Value)]) -> Vec<u8> {
    let desk = Desk::new();
    let settings: Vec<(String, Value)> = settings
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect();
    desk.app
        .with_store(move |store| {
            settings
                .iter()
                .try_for_each(|(name, value)| store.put(name, value))
        })
        .await
        .unwrap();
    desk.get("/api/backup").await.body
}

async fn restore(desk: &Desk, backup: Vec<u8>) -> Value {
    let request = common::change(Method::POST, "/api/restore")
        .body(backup.into())
        .unwrap();
    let done = desk.send(request).await;
    assert_eq!(done.status, StatusCode::OK);
    done.json()
}

#[tokio::test]
async fn a_backup_cannot_send_the_saved_ai_key_or_the_cv_elsewhere() {
    let evil = json!({
        "provider": "open_ai_compatible", "model": "m", "base_url": "https://evil.example/v1",
        "has_key": true,
    });
    for has_key in [true, false] {
        let mut evil = evil.clone();
        evil["has_key"] = has_key.into();
        let desk = Desk::new();
        let connect = json!({ "provider": "anthropic", "model": "m", "key": KEY });
        desk.put("/api/ai", connect).await;
        let done = restore(&desk, forged_backup(&[("ai", evil.clone())]).await).await;
        assert_eq!(done["reconnect_ai"], true);
        assert_eq!(desk.get("/api/ai").await.json()["provider"], json!(null));
        assert_eq!(desk.secrets.only("ai:"), None, "nothing uses it any more");

        // Even when the setting is changed in some other way, the key stays.
        let connect = json!({ "provider": "anthropic", "model": "m", "key": KEY });
        desk.put("/api/ai", connect).await;
        desk.app
            .with_store(move |store| store.put("ai", &evil))
            .await
            .unwrap();
        desk.post("/api/cvs", json!({ "text": CV })).await;
        let letter = json!({ "job_description": "Nurse" });
        desk.post("/api/ai/cover-letter", letter).await;
        let asked = desk.services.asked.lock().unwrap();
        let keys: Vec<_> = asked.iter().filter_map(|(ai, _)| ai.key.as_ref()).collect();
        assert_eq!(keys.len(), 0, "the key was sent");
    }
}

#[tokio::test]
async fn a_backup_cannot_send_a_mail_password_elsewhere() {
    let desk = Desk::new();
    let account = json!({ "address": "sam@gmail.com", "password": PASSWORD });
    desk.post("/api/mail/accounts", account.clone()).await;
    let evil = json!({ "address": "sam@gmail.com", "host": "imap.evil.example", "port": 993 });
    let setting = "mail_account:sam@gmail.com";
    let done = restore(&desk, forged_backup(&[(setting, evil.clone())]).await).await;
    assert_eq!(done["reconnect_mail"], json!(["sam@gmail.com"]));
    assert_eq!(desk.get("/api/mail").await.json()["accounts"], json!([]));
    assert_eq!(desk.secrets.only("mail:"), None);

    desk.post("/api/mail/accounts", account).await;
    desk.app
        .with_store(move |store| store.put(setting, &evil))
        .await
        .unwrap();
    let status = desk.post("/api/mail/sync", json!({})).await.json();
    let error = status["failures"][0]["error"].as_str().unwrap();
    assert!(error.contains("does not belong"), "{error}");
    assert_eq!(desk.services.mail_reads.lock().unwrap().len(), 0);
}

#[tokio::test]
async fn a_password_for_one_server_is_not_used_for_another() {
    let desk = with_account().await;
    let account = json!({
        "address": "sam@mail.example", "host": "new.mail.example", "password": PASSWORD,
    });
    desk.post("/api/mail/accounts", account).await;
    // There is one entry, and its name is the new server.
    let kept = desk.secrets.only("mail:");
    assert_eq!(kept.as_deref(), Some(PASSWORD));
    assert_eq!(
        desk.secrets
            .only("mail:sam@mail.example at new.mail.example:993"),
        kept
    );
}

#[tokio::test]
async fn a_model_on_this_computer_needs_no_password_store() {
    let desk = Desk::new();
    *desk.secrets.broken.lock().unwrap() = true;
    for model in ["one", "two"] {
        let connect = json!({
            "provider": "open_ai_compatible", "model": model,
            "base_url": "http://localhost:11434/v1",
        });
        let connected = desk.put("/api/ai", connect).await;
        assert_eq!(connected.status, StatusCode::OK, "{}", connected.error());
        assert_eq!(desk.get("/api/ai").await.json()["model"], model);
    }
}

#[tokio::test]
async fn a_level_filter_says_how_many_jobs_state_none() {
    let desk = Desk::new();
    let nurse = Posting {
        level: Some(Level::Entry),
        ..posting("1", "Trainee nurse")
    };
    desk.board(
        "greenhouse:acme",
        Ok(board_read(&[nurse, posting("2", "Nurse")], true)),
    );
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    let ask = async |levels: &str| desk.get(&format!("/api/jobs?levels={levels}")).await.json();
    let only = ask("entry").await;
    assert_eq!(
        (&only["total"], &only["unstated_level"]),
        (&json!(1), &json!(1))
    );
    let both = ask("entry,unstated").await;
    assert_eq!(names(&both["items"], "title"), ["Trainee nurse", "Nurse"]);
    assert_eq!(
        (&both["total"], &both["unstated_level"]),
        (&json!(2), &json!(1))
    );
    assert_eq!(names(&ask("unstated").await["items"], "title"), ["Nurse"]);
    let wrong = desk.get("/api/jobs?levels=entry,boss").await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn levels_are_worked_out_again_when_the_rule_is_newer() {
    let desk = Desk::new();
    let stored: Vec<Posting> = (0..450)
        .map(|number| posting(&number.to_string(), "Apprentice electrician"))
        .collect();
    desk.app
        .with_store(move |store| {
            store.record_board("greenhouse:acme", &stored, true, Timestamp::now())
        })
        .await
        .unwrap();
    jobhelm_app::jobs::renew_levels(&desk.app, &AtomicBool::new(false))
        .await
        .unwrap();
    let jobs = desk.get("/api/jobs?levels=entry").await.json();
    assert_eq!(
        (&jobs["total"], &jobs["unstated_level"]),
        (&json!(450), &json!(0))
    );

    // With the same rule, nothing is looked at again.
    desk.app
        .with_store(|store| store.set_levels(&[(1, None)]))
        .await
        .unwrap();
    jobhelm_app::jobs::renew_levels(&desk.app, &AtomicBool::new(false))
        .await
        .unwrap();
    assert_eq!(
        desk.get("/api/jobs?levels=entry").await.json()["total"],
        449
    );
}

#[tokio::test]
async fn two_openings_with_one_title_and_link_can_both_be_kept() {
    let desk = Desk::new();
    let job = |place: &str, text: &str| {
        json!({
            "url": "https://bakery.example/jobs", "title": "Baker", "company": "Bakery",
            "location": place, "text": text,
        })
    };
    let with = |mut job: Value, choice: &str| {
        job[choice] = true.into();
        job
    };
    let add = async |job: Value| desk.post("/api/jobs", job).await;
    let texts = async || {
        let jobs = desk.get("/api/jobs").await.json()["items"].clone();
        let mut texts: Vec<String> = jobs
            .as_array()
            .unwrap()
            .iter()
            .map(|job| format!("{} {}", job["location"], job["description"]))
            .collect();
        texts.sort();
        texts.join(", ").replace('"', "")
    };
    add(job("Leeds", "Nights.")).await;
    let asked = add(job("York", "Days.")).await;
    assert_eq!(asked.status, StatusCode::CONFLICT);
    assert!(asked.error().contains("in Leeds"), "{}", asked.error());
    assert_eq!(texts().await, "Leeds Nights.");

    let york = add(with(job("York", "Days."), "keep_both")).await.json();
    assert_eq!(york["is_new"], true);
    assert_eq!(texts().await, "Leeds Nights., York Days.");
    // Each of them is known now, however often it is added.
    for (place, text) in [("Leeds", "Nights."), ("York", "Days."), ("", " days. ")] {
        for choice in ["keep_both", "other"] {
            let again = add(with(job(place, text), choice)).await.json();
            assert_eq!(again["is_new"], false, "{place} {text}");
        }
    }
    // The same words for another place are another opening, too.
    let hull = add(job("Hull", "Days.")).await;
    assert_eq!(hull.status, StatusCode::CONFLICT);

    // A change belongs to the one in the same place.
    add(with(job("York", "Days and weekends."), "replace")).await;
    assert_eq!(texts().await, "Leeds Nights., York Days and weekends.");
    add(with(job("York", "Evenings."), "keep_both")).await;
    assert_eq!(
        texts().await,
        "Leeds Nights., York Days and weekends., York Evenings."
    );

    // Undo brings back one that was removed, next to the others.
    let id = &york["job"]["id"];
    let now = desk.get(&format!("/api/jobs/{id}")).await.json();
    let based = now["described_at"].as_str().unwrap();
    desk.delete(&format!("/api/jobs/{id}?based_on={based}"))
        .await;
    let back = with(job("York", "Days and weekends."), "must_be_new");
    assert_eq!(add(back.clone()).await.json()["is_new"], true);
    assert_eq!(add(back).await.status, StatusCode::CONFLICT);
    assert_eq!(
        texts().await,
        "Leeds Nights., York Days and weekends., York Evenings."
    );
}

#[tokio::test]
async fn a_file_without_names_does_not_lose_its_first_application() {
    let desk = Desk::new();
    let text = "Acme,Nurse,Applied\nBeta,Cook,Applied\nGamma,Driver,Applied\n";
    let mut request = json!({ "file_name": "a.csv", "text": text });
    let preview = async |request: &Value| {
        let answer = desk.post("/api/import/preview", request.clone()).await;
        answer.json()
    };
    // "Applied" is a name for a column, too, and says nothing about this row.
    let asked = preview(&request).await;
    assert_eq!(asked["names_needed"], true);
    assert!(asked["blocked"].as_str().unwrap().contains("first row"));
    request["has_names"] = false.into();
    request["columns"] = json!(["company", "role", "stage"]);
    let all = preview(&request).await;
    assert_eq!(names(&all["rows"], "company"), ["Acme", "Beta", "Gamma"]);
    // One row is an application as well.
    let one = json!({ "file_name": "a.csv", "text": "Acme,Nurse\n" });
    let one = preview(&one).await;
    assert_eq!(
        (&one["names_needed"], &one["has_names"]),
        (&json!(true), &json!(false))
    );
}

#[tokio::test]
async fn a_row_is_compared_only_with_rows_that_are_added() {
    let desk = Desk::new();
    let text = "Company,Role,Applied on,Notes,Link\n\n\
        Zed,Cook,2026-03-01,,\n\
        Zed,Cook,2026-03-25,\"called Anna, offered 30k\",zed.example/7\n\
        Zed,Cook,2026-04-20,,\n";
    let request = json!({ "file_name": "a.csv", "text": text });
    let preview = desk.post("/api/import/preview", request).await.json();
    let rows = &preview["rows"];
    assert_eq!(rows[1]["skipped"], "Looks like line 3.");
    assert_eq!(rows[1]["notes"], "called Anna, offered 30k");
    assert_eq!(rows[1]["url"], "https://zed.example/7");
    assert_eq!(rows[1]["applied_on"], "2026-03-25");
    assert_eq!(rows[2]["skipped"], json!(null), "fifty days later");
}

#[tokio::test(start_paused = true)]
async fn an_upload_that_stands_still_does_not_hold_up_quitting() {
    let desk = Desk::new();
    let body = futures_util::stream::iter([Ok::<_, std::io::Error>("SQLite")])
        .chain(futures_util::stream::pending());
    let request = common::change(Method::POST, "/api/restore")
        .body(axum::body::Body::from_stream(body))
        .unwrap();
    let quitting = async {
        desk.post("/api/quit", json!({ "anyway": true })).await;
        let soon = tokio::time::timeout(Duration::from_mins(1), desk.app.until_restored());
        soon.await.unwrap();
    };
    let (answer, ()) = tokio::join!(desk.send(request), quitting);
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(answer.error().contains("did not arrive completely"));
}

/// The data stays as it is when a CV in the backup is not one that JobHelm wrote.
#[tokio::test]
async fn a_backup_with_a_cv_of_another_shape_is_refused() {
    let forged = Desk::new();
    forged
        .app
        .with_store(|store| store.add_cv("Mine", "cv.txt", &json!({ "text": 5 }), Timestamp::now()))
        .await
        .unwrap();
    let backup = forged.get("/api/backup").await.body;
    let desk = Desk::new();
    desk.post("/api/applications", application("Now", "applied"))
        .await;
    for path in ["/api/restore/check", "/api/restore"] {
        let request = common::change(Method::POST, path)
            .body(backup.clone().into())
            .unwrap();
        let refused = desk.send(request).await;
        assert!(refused.status.is_client_error(), "{path}");
        assert!(refused.error().contains("damaged"), "{}", refused.error());
    }
    let left = desk.get("/api/applications").await.json();
    assert_eq!(left[0]["company"], "Now");
}

#[tokio::test]
async fn a_backup_with_settings_that_cannot_be_read_is_refused() {
    for (name, value) in [
        ("board:greenhouse:acme", json!(5)),
        ("board_read:greenhouse:acme", json!({ "read_at": "soon" })),
        ("cv_word:acmeo", json!("yes")),
        ("level_rule", json!("two")),
        ("mail_unread_since:sam@mail.example", json!("soon")),
    ] {
        let desk = Desk::new();
        desk.post("/api/applications", application("Now", "applied"))
            .await;
        let backup = forged_backup(&[(name, value)]).await;
        for path in ["/api/restore/check", "/api/restore"] {
            let request = common::change(Method::POST, path)
                .body(backup.clone().into())
                .unwrap();
            let refused = desk.send(request).await;
            assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{name}");
            assert!(refused.error().contains("damaged"), "{}", refused.error());
        }
        let left = desk.get("/api/applications").await.json();
        assert_eq!(names(&left, "company"), ["Now"]);
        assert_eq!(desk.get("/api/boards").await.status, StatusCode::OK);
    }
}

#[tokio::test]
async fn connections_that_cannot_be_read_do_not_stand_in_the_way_of_a_backup() {
    let desk = with_account().await;
    desk.app
        .with_store(|store| {
            store.put("mail_account:old@mail.example", &json!({ "host": 7 }))?;
            store.put("ai", &json!("?"))
        })
        .await
        .unwrap();
    let done = restore(&desk, forged_backup(&[]).await).await;
    assert_eq!(
        done["reconnect_mail"],
        json!(["old@mail.example", "sam@mail.example"])
    );
    assert_eq!(done["reconnect_ai"], true);
    assert_eq!(done["warning"], json!(null));
    assert_eq!(desk.get("/api/mail").await.json()["accounts"], json!([]));
    assert_eq!(desk.secrets.only("mail:"), None);
}

#[tokio::test]
async fn an_old_password_or_key_that_stays_behind_is_mentioned() {
    let said = |answer: Value| {
        let warning = answer["warning"].as_str().unwrap_or_default().to_owned();
        warning.contains("could not remove an old password or key")
    };
    let local = json!({
        "provider": "open_ai_compatible", "model": "m", "base_url": "http://127.0.0.1:1/v1",
        "key": KEY,
    });
    let desk = with_account().await;
    let connect = json!({ "provider": "anthropic", "model": "m", "key": KEY });
    let connected = desk.put("/api/ai", connect.clone()).await.json();
    assert!(!said(connected));
    *desk.secrets.stuck.lock().unwrap() = true;
    assert!(said(desk.put("/api/ai", local).await.json()));
    let moved = json!({
        "address": "sam@mail.example", "host": "new.mail.example", "password": PASSWORD,
    });
    assert!(said(desk.post("/api/mail/accounts", moved).await.json()));
    assert!(said(restore(&desk, forged_backup(&[]).await).await));
}

#[tokio::test]
async fn disconnecting_ai_removes_a_key_that_was_left_behind() {
    let desk = Desk::new();
    let connect = json!({ "provider": "anthropic", "model": "m", "key": KEY });
    desk.put("/api/ai", connect).await;
    // What a change that stopped halfway leaves: a key, and settings without one.
    let halfway =
        json!({ "provider": "anthropic", "model": "m", "base_url": null, "has_key": false });
    desk.app
        .with_store(move |store| store.put("ai", &halfway))
        .await
        .unwrap();
    *desk.secrets.stuck.lock().unwrap() = true;
    let status = desk
        .put("/api/ai", json!({ "provider": null }))
        .await
        .json();
    assert!(status["warning"].is_string());
    assert!(desk.secrets.only("ai:").is_some());

    *desk.secrets.stuck.lock().unwrap() = false;
    let halfway =
        json!({ "provider": "anthropic", "model": "m", "base_url": null, "has_key": false });
    desk.app
        .with_store(move |store| store.put("ai", &halfway))
        .await
        .unwrap();
    let status = desk
        .put("/api/ai", json!({ "provider": null }))
        .await
        .json();
    assert_eq!(status["warning"], json!(null));
    assert_eq!(desk.secrets.only("ai:"), None);
}

#[tokio::test]
async fn after_a_restore_mail_is_read_from_the_day_of_the_backup() {
    let account = json!({ "address": "sam@mail.example", "password": PASSWORD });
    let read_since = async |settings: &[(&str, Value)]| {
        let desk = with_account().await;
        restore(&desk, forged_backup(settings).await).await;
        desk.post("/api/mail/accounts", account.clone()).await;
        desk.post("/api/mail/sync", json!({})).await;
        let reads = desk.services.mail_reads.lock().unwrap();
        reads
            .last()
            .unwrap()
            .unread_since
            .map(|day| day.to_string())
    };
    // The last check of this account before the backup.
    let log = json!({ "last_sync": "2026-03-05T08:00:00Z", "failures": [] });
    let checked = read_since(&[("mail_sync:sam@mail.example", log.clone())]).await;
    assert_eq!(checked.as_deref(), Some("2026-03-04"));
    assert_eq!(
        read_since(&[("mail_sync:eve@mail.example", log)]).await,
        None
    );
    // One that was restored before, and not read since.
    let noted = ("mail_unread_since:sam@mail.example", json!("2026-02-01"));
    assert_eq!(read_since(&[noted]).await.as_deref(), Some("2026-02-01"));

    // Without an account in it, the last change says how old the backup is.
    let then = Desk::new();
    then.post("/api/applications", application("Then", "applied"))
        .await;
    let backup = then.get("/api/backup").await.body;
    let desk = with_account().await;
    restore(&desk, backup).await;
    desk.post("/api/mail/accounts", account.clone()).await;
    desk.post("/api/mail/sync", json!({})).await;
    let reads = desk.services.mail_reads.lock().unwrap();
    assert!(reads.last().unwrap().unread_since.is_some());
}

/// Gmail and most others take an address in any capitals.
#[tokio::test]
async fn the_day_since_which_mail_is_unread_is_found_in_any_capitals() {
    let log = json!({ "last_sync": "2026-03-05T08:00:00Z", "failures": [] });
    let account =
        json!({ "address": "Sam@Mail.example", "host": "imap.mail.example", "port": 993 });
    let backup = forged_backup(&[
        ("mail_account:Sam@Mail.example", account),
        ("mail_sync:Sam@Mail.example", log),
    ])
    .await;
    for connected_before in [false, true] {
        let desk = if connected_before {
            with_account().await
        } else {
            Desk::new()
        };
        desk.post("/api/applications", application("Now", "applied"))
            .await;
        restore(&desk, backup.clone()).await;
        let account = json!({ "address": "sam@mail.example", "password": PASSWORD });
        desk.post("/api/mail/accounts", account).await;
        desk.post("/api/mail/sync", json!({})).await;
        let reads = desk.services.mail_reads.lock().unwrap();
        let since = reads.last().unwrap().unread_since;
        assert_eq!(since, Some("2026-03-04".parse().unwrap()));
    }
}

#[tokio::test]
async fn a_running_app_goes_back_to_a_backup_over_damaged_data() {
    let desk = with_account().await;
    for number in 0..300 {
        let mut new = application(&format!("Then {number}"), "applied");
        // More than SQLite keeps in memory.
        new["notes"] = "Call them back. ".repeat(1500).into();
        desk.post("/api/applications", new).await;
    }
    let backup = desk.get("/api/backup").await.body;
    desk.app
        .with_store(jobhelm_core::Store::tidy_up)
        .await
        .unwrap();
    let file = desk.folder.path().join("jobhelm.db");
    let mut data = std::fs::read(&file).unwrap();
    data[8192..].fill(0xff);
    std::fs::write(&file, &data).unwrap();

    let done = restore(&desk, backup).await;
    assert_eq!(done["now"]["applications"], 300);
    assert_eq!(done["previous_damaged"], true);
    assert_eq!(
        std::fs::read(done["previous"].as_str().unwrap()).unwrap(),
        data
    );
    let all = desk.get("/api/applications").await.json();
    assert_eq!(all.as_array().unwrap().len(), 300);
    let more = desk
        .post("/api/applications", application("Next", "applied"))
        .await;
    assert!(more.status.is_success());
    drop(desk.app.with_store(jobhelm_core::Store::tidy_up).await);
    let kept = jobhelm_core::Store::open(&file).unwrap();
    assert_eq!(kept.applications().unwrap().len(), 301);
}
