//! What each route does, through the router.

#![allow(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure report"
)]

mod common;

use std::time::Duration;

use axum::http::{StatusCode, header};
use common::{
    Answer, CV, Desk, KEY, MailRead, PASSWORD, application, board_read, failed, posting, reply,
};
use jiff::Timestamp;
use jobhelm_app::{App, server};
use jobhelm_core::{Level, Posting, Signal, Workplace};
use jobhelm_mail::{Checkpoint, FolderRead};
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
    desk.board("greenhouse:globex", failed("It did not answer."));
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

    describe(failed("The board did not answer."));
    let job = desk.get(&path).await;
    assert_eq!(job.status, StatusCode::OK);
    let job = job.json();
    assert_eq!(job["title"], "Nurse");
    assert_eq!(job["description_error"], "The board did not answer.");
    desk.put("/api/cv", json!({ "text": CV })).await;
    let review = desk.post("/api/cv/review", json!({ "job_id": id })).await;
    assert_eq!(review.status, StatusCode::BAD_GATEWAY);

    describe(Ok(Some("You must know Excel.".into())));
    let job = desk.get(&path).await.json();
    assert_eq!(job["description"], "You must know Excel.");
    assert_eq!(job["description_error"], json!(null));
    describe(failed("It is fetched only once."));
    assert_eq!(desk.get(&path).await.json(), job);
    let review = desk.post("/api/cv/review", json!({ "job_id": id })).await;
    assert_eq!(review.json()["missing"], json!(["Excel"]));

    assert_eq!(desk.get("/api/jobs/99").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_catalog_is_passed_on() {
    let catalog = Desk::new().get("/api/catalog").await.json();
    assert!(names(&catalog, "board").contains(&"greenhouse:aclu".to_owned()));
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
    let name = "mail:sam@mail.example";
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
    assert_eq!(desk.get("/api/cv").await.json(), json!(null));
    let early = desk.post("/api/cv/review", json!({})).await;
    assert_eq!(early.status, StatusCode::CONFLICT);
    assert_eq!(early.error(), "Add your CV first.");

    let saved = desk.upload("C:\\Users\\Sam\\cv.txt", CV.as_bytes()).await;
    assert_eq!(saved.status, StatusCode::OK);
    let saved = saved.json();
    assert_eq!(saved["file_name"], "cv.txt");
    assert!(saved["text"].as_str().unwrap().contains("Sam Ruiz"));

    for (name, content) in [("a.pdf", &b"%PDF-1.7 broken"[..]), ("b.txt", b"")] {
        let refused = desk.upload(name, content).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{name}");
        assert_ne!(refused.error(), "");
    }
    assert_eq!(desk.get("/api/cv").await.json(), saved, "the old one stays");

    let review = desk.post("/api/cv/review", json!({})).await.json();
    assert!(review["score"].as_u64().unwrap() > 50);
    assert_eq!(review["groups"].as_array().unwrap().len(), 7);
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
async fn the_employer_is_not_a_term_that_a_cv_lacks() {
    let desk = Desk::new();
    desk.put("/api/cv", json!({ "text": CV })).await;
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
    desk.put("/api/cv", json!({ "text": CV })).await;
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

#[tokio::test]
async fn a_cv_can_be_pasted_as_text() {
    let desk = Desk::new();
    let saved = desk.put("/api/cv", json!({ "text": CV })).await.json();
    assert_eq!(saved["file_name"], "Pasted text");
    assert_eq!(desk.get("/api/cv").await.json(), saved);
    for empty in [json!({ "text": "  " }), json!({})] {
        let refused = desk.put("/api/cv", empty).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    }
    assert_eq!(desk.get("/api/cv").await.json(), saved);
}

#[tokio::test]
async fn a_cv_upload_without_a_file_is_refused() {
    let desk = Desk::new();
    let request = common::change(axum::http::Method::PUT, "/api/cv")
        .header(header::CONTENT_TYPE, "multipart/form-data; boundary=edge")
        .body("--edge--\r\n".into())
        .unwrap();
    let answer = desk.send(request).await;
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
async fn a_locked_password_store_changes_no_ai_settings() {
    let desk = Desk::new();
    let connect = |url: &str, key: &str| {
        json!({ "provider": "open_ai_compatible", "model": "m", "base_url": url, "key": key })
    };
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
    let kept = desk.secrets.kept.lock().unwrap().get("ai").cloned();
    assert_eq!(kept.as_deref(), Some(KEY));
}

#[tokio::test]
#[expect(
    clippy::await_holding_lock,
    reason = "the lock stands for a question from the system's password store"
)]
async fn ai_settings_stay_without_their_key_while_it_is_changed() {
    let desk = Desk::new();
    let connect = |url: &str, key: &str| {
        json!({ "provider": "open_ai_compatible", "model": "m", "base_url": url, "key": key })
    };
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
    assert_eq!(desk.get("/api/ai").await.json()["connected"], false);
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
    let kept = desk.secrets.kept.lock().unwrap().get("ai").cloned();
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
    let connect = |url: &str, model: &str| {
        json!({ "provider": "open_ai_compatible", "model": model, "base_url": url })
    };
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
    let kept = desk.secrets.kept.lock().unwrap().get("ai").cloned();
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
    assert_eq!(removed["connected"], false);
    assert!(desk.secrets.kept.lock().unwrap().is_empty());
}
