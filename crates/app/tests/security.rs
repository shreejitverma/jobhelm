//! Who may talk to the server, and what it never gives away.

#![allow(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure report"
)]

mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::{Desk, KEY, PASSWORD, application, board_read, change, posting};
use jobhelm_core::Posting;
use serde_json::json;

/// Every route that changes something.
const CHANGES: [(Method, &str); 36] = [
    (Method::POST, "/api/jobs/1/hidden"),
    (Method::POST, "/api/boards"),
    (Method::DELETE, "/api/boards/greenhouse:acme"),
    (Method::POST, "/api/refresh"),
    (Method::POST, "/api/applications"),
    (Method::PUT, "/api/applications/1"),
    (Method::DELETE, "/api/applications/1"),
    (Method::POST, "/api/mail/accounts"),
    (Method::DELETE, "/api/mail/accounts/sam@mail.example"),
    (Method::POST, "/api/mail/sync"),
    (Method::POST, "/api/suggestions/1"),
    (Method::POST, "/api/cvs"),
    (Method::POST, "/api/cv/review"),
    (Method::PUT, "/api/ai"),
    (Method::POST, "/api/ai/improve-cv"),
    (Method::POST, "/api/ai/answer"),
    (Method::POST, "/api/jobs"),
    (Method::DELETE, "/api/jobs/1"),
    (Method::POST, "/api/people"),
    (Method::PUT, "/api/people/1"),
    (Method::DELETE, "/api/people/1"),
    (Method::PUT, "/api/applications/1/people/1"),
    (Method::DELETE, "/api/applications/1/people/1"),
    (Method::PUT, "/api/applications/1/people/1/asked"),
    (Method::POST, "/api/applications/1/people/1/followed-up"),
    (Method::PUT, "/api/cvs/1?based_on=2026-01-01T00:00:00Z"),
    (Method::PUT, "/api/cvs/1/name"),
    (Method::POST, "/api/cvs/1/main"),
    (Method::PUT, "/api/cvs/1/answers"),
    (Method::POST, "/api/cv/words"),
    (Method::DELETE, "/api/cv/words/acmeo"),
    (Method::POST, "/api/quit"),
    (Method::POST, "/api/import"),
    (Method::DELETE, "/api/import/1"),
    (Method::POST, "/api/restore"),
    (Method::POST, "/api/restore/check"),
];

fn with(host: Option<&str>, origin: Option<&str>, mark: Option<&str>) -> Request<Body> {
    let mut request = Request::post("/api/applications").header("content-type", "application/json");
    for (name, value) in [("host", host), ("origin", origin), ("x-jobhelm", mark)] {
        if let Some(value) = value {
            request = request.header(name, value);
        }
    }
    request
        .body(Body::from(application("Acme", "saved").to_string()))
        .unwrap()
}

#[tokio::test]
async fn only_requests_for_this_computer_are_answered() {
    let desk = Desk::new();
    for path in ["/", "/api/applications", "/assets/app-1a2b.js"] {
        for host in ["evil.example:4627", "127.0.0.1.evil.example", "10.0.0.7"] {
            let request = Request::get(path).header("host", host);
            let answer = desk.send(request.body(Body::empty()).unwrap()).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{host}{path}");
            assert!(answer.error().contains("this computer"));
        }
        let no_host = Request::get(path).body(Body::empty()).unwrap();
        assert_eq!(desk.send(no_host).await.status, StatusCode::FORBIDDEN);
        let two_hosts = Request::get(path)
            .header("host", "127.0.0.1:4627")
            .header("host", "evil.example");
        let answer = desk.send(two_hosts.body(Body::empty()).unwrap()).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
        for host in ["127.0.0.1:4627", "localhost:4627", "[::1]:4627"] {
            let request = Request::get(path).header("host", host);
            let answer = desk.send(request.body(Body::empty()).unwrap()).await;
            assert_eq!(answer.status, StatusCode::OK, "{host}{path}");
        }
    }
    let proxied = Request::get("http://evil.example/api/applications")
        .header("host", "127.0.0.1:4627")
        .body(Body::empty())
        .unwrap();
    assert_eq!(desk.send(proxied).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_change_needs_the_header_and_our_own_origin() {
    let desk = Desk::new();
    let (host, own) = (Some("localhost:4627"), Some("http://localhost:4627"));
    for refused in [
        with(host, own, None),
        with(host, own, Some("0")),
        with(host, Some("https://evil.example"), Some("1")),
        with(host, Some("null"), Some("1")),
        with(host, Some("http://localhost:3000"), Some("1")),
        with(host, Some("https://localhost:4627"), Some("1")),
        with(host, Some("http://localhost:4627.evil.example"), Some("1")),
        with(Some("evil.example"), Some("http://evil.example"), Some("1")),
    ] {
        let description = format!("{:?}", refused.headers());
        let answer = desk.send(refused).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{description}");
    }
    assert_eq!(desk.get("/api/applications").await.json(), json!([]));

    for allowed in [with(host, own, Some("1")), with(host, None, Some("1"))] {
        assert_eq!(desk.send(allowed).await.status, StatusCode::CREATED);
    }
}

#[tokio::test]
async fn every_route_that_changes_something_is_guarded() {
    let desk = Desk::new();
    for (method, path) in CHANGES {
        let request = Request::builder()
            .method(method.clone())
            .uri(path)
            .header("host", "127.0.0.1:4627")
            .header("content-type", "application/json");
        let answer = desk.send(request.body(Body::from("{}")).unwrap()).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {path}");
    }
}

#[tokio::test]
async fn another_website_cannot_start_any_request_for_data() {
    let desk = Desk::new();
    let listed = Posting {
        description: String::new(),
        ..posting("1", "Nurse")
    };
    desk.board("greenhouse:acme", Ok(board_read(&[listed], true)));
    desk.post("/api/boards", json!({ "url": "greenhouse:acme" }))
        .await;
    desk.services
        .descriptions
        .lock()
        .unwrap()
        .insert("1".into(), Ok(Some("You must know Excel.".into())));
    let reads = [
        (Method::GET, "/api/jobs/1"),
        (Method::HEAD, "/api/jobs/1"),
        (Method::GET, "/api/applications"),
        (Method::GET, "/api/export"),
    ];
    for (method, path) in CHANGES.into_iter().chain(reads) {
        for site in ["cross-site", "same-site", "same-origin, none"] {
            let request = change(method.clone(), path).header("sec-fetch-site", site);
            let answer = desk.send(request.body(Body::empty()).unwrap()).await;
            assert_eq!(
                answer.status,
                StatusCode::FORBIDDEN,
                "{method} {path} {site}"
            );
        }
    }
    let job = desk
        .app
        .with_store(|store| store.job(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(job.posting.description, "", "nothing was fetched");

    for site in ["same-origin", "none"] {
        let request = Request::get("/api/jobs/1")
            .header("host", "127.0.0.1:4627")
            .header("sec-fetch-site", site);
        let answer = desk.send(request.body(Body::empty()).unwrap()).await;
        assert_eq!(answer.status, StatusCode::OK, "{site}");
        assert_eq!(answer.json()["description"], "You must know Excel.");
    }
    // A link on another site may open the app itself.
    let page = Request::get("/")
        .header("host", "127.0.0.1:4627")
        .header("sec-fetch-site", "cross-site");
    let page = desk.send(page.body(Body::empty()).unwrap()).await;
    assert_eq!(page.status, StatusCode::OK);
}

#[tokio::test]
async fn other_sites_get_no_permission_to_ask() {
    let desk = Desk::new();
    let question = Request::options("/api/applications")
        .header("host", "127.0.0.1:4627")
        .header("origin", "https://evil.example")
        .header("access-control-request-method", "POST")
        .header("access-control-request-headers", "x-jobhelm")
        .body(Body::empty())
        .unwrap();
    let answer = desk.send(question).await;
    assert!(!answer.status.is_success());
    let allow = header::ACCESS_CONTROL_ALLOW_ORIGIN;
    assert!(!answer.headers.contains_key(&allow));
    let read = desk.get("/api/applications").await;
    assert!(!read.headers.contains_key(&allow));
}

#[tokio::test]
async fn every_response_has_the_protective_headers() {
    let desk = Desk::new();
    let refused = with(Some("evil.example"), None, None);
    for answer in [
        desk.get("/").await,
        desk.get("/api/overview").await,
        desk.get("/api/nothing").await,
        desk.send(refused).await,
    ] {
        let policy = answer.header(header::CONTENT_SECURITY_POLICY);
        assert!(policy.starts_with("default-src 'none'; script-src 'self';"));
        assert!(policy.contains("frame-ancestors 'none'"));
        assert!(!policy.contains("unsafe"));
        assert_eq!(answer.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
        assert_eq!(answer.header(header::X_FRAME_OPTIONS), "DENY");
    }
    let data = desk.get("/api/overview").await;
    assert_eq!(data.header(header::CACHE_CONTROL), "no-store");
}

#[tokio::test]
async fn requests_that_are_too_large_are_refused() {
    let desk = Desk::new();
    let mut large = application("Acme", "saved");
    large["notes"] = "x".repeat(1024 * 1024).into();
    let answer = desk.post("/api/applications", large).await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(answer.error().contains("too long"));

    let file = vec![b'x'; 11 * 1024 * 1024];
    let answer = desk.upload("cv.txt", &file).await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(answer.error().contains("10 MB"));
    assert_eq!(desk.get("/api/cvs").await.json(), json!([]));

    // Ten megabytes arrive, and then the reader finds that it is no CV.
    let allowed = vec![b'x'; 10 * 1024 * 1024];
    let answer = desk.upload("cv.txt", &allowed).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_request_that_makes_no_sense_gets_a_plain_answer_that_quotes_nothing() {
    let desk = Desk::new();
    for body in [
        format!("{{\"address\": \"sam@mail.example\", \"password\": [\"{PASSWORD}\"]}}"),
        format!("{{\"address\": 1, \"password\": \"{PASSWORD}\"}}"),
        format!("\"{PASSWORD}"),
        String::new(),
    ] {
        let request = change(Method::POST, "/api/mail/accounts")
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        let answer = desk.send(request).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert!(!answer.error().contains("horse"));
    }
    let form = change(Method::POST, "/api/applications")
        .header("content-type", "text/plain")
        .body(Body::from(application("Acme", "saved").to_string()))
        .unwrap();
    assert_eq!(desk.send(form).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn unknown_addresses_and_methods_get_a_plain_answer() {
    let desk = Desk::new();
    for path in [
        "/api",
        "/api/",
        "/api/nothing",
        "/api/applications/x/history",
    ] {
        let answer = desk.get(path).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
        assert_ne!(answer.error(), "");
    }
    for (method, path) in [(Method::DELETE, "/api/jobs"), (Method::POST, "/")] {
        let answer = desk.change(method, path, &json!({})).await;
        assert_eq!(answer.status, StatusCode::METHOD_NOT_ALLOWED);
        assert_ne!(answer.error(), "");
    }
}

#[tokio::test]
async fn secrets_are_only_in_the_password_store() {
    let desk = Desk::new();
    let mut seen = String::new();
    let account = json!({ "address": "sam@mail.example", "password": PASSWORD });
    seen += &desk.post("/api/mail/accounts", account).await.text();
    let ai = json!({ "provider": "anthropic", "model": "some-model", "key": KEY });
    seen += &desk.put("/api/ai", ai).await.text();
    for path in ["/api/mail", "/api/ai", "/api/export"] {
        seen += &desk.get(path).await.text();
    }
    seen += &desk.settings().await;
    assert!(seen.contains("sam@mail.example") && seen.contains("some-model"));
    assert!(!seen.contains(PASSWORD) && !seen.contains(KEY));

    let kept = desk.secrets.kept.lock().unwrap().clone();
    assert_eq!(
        kept["mail:sam@mail.example at imap.mail.example:993"],
        PASSWORD
    );
    let key = kept.iter().find(|(name, _)| name.starts_with("ai:"));
    assert_eq!(key.unwrap().1, KEY);
}
