//! Every adapter against recorded answers, served by a local HTTP server.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jobhelm_core::{Level, Posting, Workplace};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

use crate::{Board, BoardRead, Client, SourceError};

/// Answers each `/host/path?query` with its next prepared answer, then repeats
/// the last one. A route that ends in `*` answers every path that starts so.
/// Anything else is a 404.
struct Server {
    url: Url,
    asked: Arc<Mutex<Vec<String>>>,
    busiest: Arc<Mutex<(usize, usize)>>,
}

type Answers = Vec<(u16, &'static str, String)>;

fn ok(body: &str) -> (u16, &'static str, String) {
    (200, "", body.to_owned())
}

impl Server {
    async fn start(routes: impl IntoIterator<Item = (&'static str, Answers)>) -> Self {
        Self::start_slow(routes, Duration::ZERO).await
    }

    async fn start_slow(
        routes: impl IntoIterator<Item = (&'static str, Answers)>,
        delay: Duration,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let routes: Arc<Mutex<HashMap<&str, Answers>>> =
            Arc::new(Mutex::new(routes.into_iter().collect()));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let busiest = Arc::new(Mutex::new((0, 0)));
        let (log, busy) = (Arc::clone(&asked), Arc::clone(&busiest));
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let (routes, log, busy) =
                    (Arc::clone(&routes), Arc::clone(&log), Arc::clone(&busy));
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    let mut buffer = [0; 4096];
                    while !request.ends_with(b"\r\n\r\n") {
                        let read = stream.read(&mut buffer).await.unwrap();
                        if read == 0 {
                            return;
                        }
                        request.extend_from_slice(&buffer[..read]);
                    }
                    {
                        let mut busy = busy.lock().unwrap();
                        busy.0 += 1;
                        busy.1 = busy.1.max(busy.0);
                    }
                    tokio::time::sleep(delay).await;
                    let request = String::from_utf8(request).unwrap();
                    assert!(request.contains("JobHelm/"), "an honest User-Agent");
                    let path = request.split(' ').nth(1).unwrap().to_owned();
                    let (status, headers, body) = {
                        let mut routes = routes.lock().unwrap();
                        match routes.get_mut(path.as_str()) {
                            Some(answers) if answers.len() > 1 => answers.remove(0),
                            Some(answers) => answers[0].clone(),
                            None => match routes.iter().find(|(route, _)| {
                                route
                                    .strip_suffix('*')
                                    .is_some_and(|start| path.starts_with(start))
                            }) {
                                Some((_, answers)) => answers[0].clone(),
                                None => (404, "", String::new()),
                            },
                        }
                    };
                    log.lock().unwrap().push(path);
                    busy.lock().unwrap().0 -= 1;
                    let head = format!(
                        "HTTP/1.1 {status} X\r\nConnection: close\r\n{headers}Content-Length: {}\r\n\r\n",
                        body.len()
                    );
                    stream.write_all(head.as_bytes()).await.unwrap();
                    // The client may hang up on an answer that is too large.
                    let _ = stream.write_all(body.as_bytes()).await;
                });
            }
        });
        Self {
            url,
            asked,
            busiest,
        }
    }

    fn client(&self) -> Client {
        Client::local(self.url.clone())
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

fn board(key: &str) -> Board {
    Board::from_key(key).unwrap()
}

async fn read(key: &str, routes: impl IntoIterator<Item = (&'static str, Answers)>) -> BoardRead {
    let server = Server::start(routes).await;
    server.client().read(&board(key), None).await.unwrap()
}

macro_rules! fixture {
    ($name:literal) => {
        ok(include_str!(concat!(
            "../../tests/fixtures/",
            $name,
            ".json"
        )))
    };
}

const GREENHOUSE: &str =
    "/boards-api.greenhouse.io/v1/boards/maplewood/jobs?content=true&pay_transparency=true";
/// The last posting of the Lever fixture, which is where its next page starts.
const LEVER_LAST: &str =
    r#"[{"id":"7aa","text":"Scheduler","hostedUrl":"https://jobs.lever.co/brightwire/7aa"}]"#;
const REMOTIVE: &str = "/remotive.com/api/remote-jobs";

#[tokio::test]
async fn greenhouse() {
    let read = read(
        "greenhouse:maplewood",
        [(GREENHOUSE, vec![fixture!("greenhouse")])],
    )
    .await;
    assert!(read.complete);
    assert_eq!(
        read.postings[0],
        Posting {
            source: "greenhouse:maplewood".to_owned(),
            external_id: "8412250".to_owned(),
            company: "Maplewood Care".to_owned(),
            title: "Senior Ward Nurse".to_owned(),
            url: "https://job-boards.greenhouse.io/maplewood/jobs/8412250".to_owned(),
            location: "Leeds / Remote (UK)".to_owned(),
            workplace: Some(Workplace::Remote),
            level: Some(Level::Senior),
            posted_on: Some("2026-11-23".parse().unwrap()),
            description: "Look after patients & families.\n\n- Night shifts\n- Registration"
                .to_owned(),
            pay: Some("The hourly base pay range for this role is: GBP 17.75 to 19.00".to_owned()),
        }
    );
    assert_eq!(
        read.postings[1].url,
        "https://careers.maplewood.example/jobs?gh_jid=8412251"
    );
    assert_eq!(read.postings[1].posted_on, None);
}

#[tokio::test]
async fn lever_reads_until_nothing_new_comes() {
    let read = read(
        "lever:brightwire",
        [
            (
                "/api.lever.co/v0/postings/brightwire?mode=json&skip=0&limit=100",
                vec![fixture!("lever")],
            ),
            (
                "/api.lever.co/v0/postings/brightwire?mode=json&skip=1&limit=100",
                vec![ok(LEVER_LAST)],
            ),
        ],
    )
    .await;
    assert!(read.complete);
    let job = &read.postings[0];
    assert_eq!(
        (job.company.as_str(), job.location.as_str()),
        ("Brightwire", "Porto; Braga")
    );
    assert_eq!((job.workplace, job.level), (Some(Workplace::OnSite), None));
    assert_eq!(job.posted_on, Some("2026-08-11".parse().unwrap()));
    assert_eq!(
        job.description,
        "Wire new homes.\n\nYou bring\n\n- A licence\n- Own tools\n\nEqual opportunity."
    );
    assert_eq!(read.postings[1].workplace, Some(Workplace::Remote));
}

#[tokio::test]
async fn lever_looks_in_europe_when_the_global_region_has_no_such_board() {
    let server = Server::start([
        (
            "/api.eu.lever.co/v0/postings/brightwire?mode=json&skip=0&limit=100",
            vec![fixture!("lever")],
        ),
        (
            "/api.eu.lever.co/v0/postings/brightwire?mode=json&skip=1&limit=100",
            vec![ok(LEVER_LAST)],
        ),
    ])
    .await;
    let read = server
        .client()
        .read(&board("lever:brightwire"), Some("Bright Wire Ltd"))
        .await
        .unwrap();
    assert!(read.complete);
    assert_eq!(read.postings[0].company, "Bright Wire Ltd");
    let missing = server.client().read(&board("lever:nobody"), None).await;
    assert_eq!(
        missing,
        Err(SourceError::NotFound {
            board: "lever:nobody".to_owned()
        })
    );
}

#[tokio::test]
async fn ashby_skips_unlisted_postings() {
    let path = "/api.ashbyhq.com/posting-api/job-board/tidy%20books?includeCompensation=true";
    let read = read("ashby:tidy books", [(path, vec![fixture!("ashby")])]).await;
    assert!(read.complete);
    assert_eq!(read.postings.len(), 1);
    let job = &read.postings[0];
    assert_eq!(
        (job.company.as_str(), job.location.as_str()),
        ("Tidy Books", "Dublin; Cork")
    );
    assert_eq!((job.workplace, job.level), (Some(Workplace::Hybrid), None));
}

#[tokio::test]
async fn workable() {
    let path = "/www.workable.com/api/accounts/harbour?details=true";
    let read = read("workable:harbour", [(path, vec![fixture!("workable")])]).await;
    assert!(read.complete);
    let [teacher, tutor] = &read.postings[..] else {
        panic!("two postings")
    };
    assert_eq!(
        (teacher.company.as_str(), teacher.location.as_str()),
        (
            "Harbour School",
            "Athens, Attica, Greece; Patras, Achaea, Greece"
        )
    );
    assert_eq!(
        (teacher.workplace, tutor.workplace),
        (None, Some(Workplace::Remote))
    );
    assert_eq!(teacher.description, "Teach\n\nAges 11 to 18.");
    assert_eq!(tutor.location, "Greece");
}

const SMART_1: &str = "/api.smartrecruiters.com/v1/companies/northmill/postings?limit=100&offset=0";
const SMART_2: &str = "/api.smartrecruiters.com/v1/companies/northmill/postings?limit=100&offset=1";

#[tokio::test]
async fn smartrecruiters_reads_every_page_and_descriptions_on_request() {
    let server = Server::start([
        (SMART_1, vec![fixture!("smartrecruiters-1")]),
        (SMART_2, vec![fixture!("smartrecruiters-2")]),
        (
            "/api.smartrecruiters.com/v1/companies/northmill/postings/744000168756468",
            vec![fixture!("smartrecruiters-posting")],
        ),
    ])
    .await;
    let (client, board) = (server.client(), board("smartrecruiters:northmill"));
    let read = client.read(&board, None).await.unwrap();
    assert!(read.complete);
    assert_eq!(read.postings.len(), 3);
    assert_eq!(
        read.postings[0].url,
        "https://jobs.smartrecruiters.com/NorthMill/744000168756468"
    );
    assert_eq!(read.postings[1].location, "Lille, Hauts-de-France, France");
    assert_eq!(read.postings[1].workplace, Some(Workplace::Hybrid));
    let text = client
        .description(&board, "744000168756468")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        text,
        "Job Description\n\nRun the looms.\n\nQualifications\n\n- Care\n\nCompany Description\n\nWe spin yarn."
    );
    let other = client.description(&Board::Remotive, "1").await;
    assert_eq!(other, Ok(None));
}

/// The board is fine, and only this job is gone. The service still shows a
/// closed job, marked as inactive, and answers 404 for one it has deleted.
#[tokio::test]
async fn a_job_that_closed_is_not_taken_for_a_missing_board() {
    let posting = "/api.smartrecruiters.com/v1/companies/northmill/postings/744000168756468";
    let (status, headers, body) = fixture!("smartrecruiters-posting");
    let inactive = body.replace(r#""active":true"#, r#""active":false"#);
    assert_ne!(inactive, body);
    for answer in [(status, headers, inactive), (404, "", String::new())] {
        let server = Server::start([(posting, vec![answer])]).await;
        let client = server.client();
        let closed = client
            .description(&board("smartrecruiters:northmill"), "744000168756468")
            .await;
        assert_eq!(closed, Err(SourceError::JobClosed));
        assert!(
            closed
                .unwrap_err()
                .to_string()
                .starts_with("this job is no longer listed")
        );
    }
}

#[tokio::test]
async fn a_missing_later_page_does_not_mean_a_missing_board() {
    let board = read(
        "smartrecruiters:northmill",
        [(SMART_1, vec![fixture!("smartrecruiters-1")])],
    )
    .await;
    assert_eq!((board.postings.len(), board.complete), (2, false));
    assert_eq!(
        board.problem,
        Some(SourceError::Shortened {
            host: "api.smartrecruiters.com".to_owned()
        })
    );
}

#[tokio::test]
async fn a_failed_later_page_keeps_the_first_and_says_what_went_wrong() {
    let down = || vec![(500, "", String::new())];
    let board = read(
        "smartrecruiters:northmill",
        [
            (SMART_1, vec![fixture!("smartrecruiters-1")]),
            (SMART_2, down()),
        ],
    )
    .await;
    assert_eq!((board.postings.len(), board.complete), (2, false));
    let host = "api.smartrecruiters.com".to_owned();
    assert_eq!(
        board.problem,
        Some(SourceError::Status {
            host,
            status: 500,
            retry_after: None
        })
    );

    let feed = read(
        "arbeitnow",
        [
            (
                "/www.arbeitnow.com/api/job-board-api?page=1",
                vec![fixture!("arbeitnow-1")],
            ),
            ("/www.arbeitnow.com/api/job-board-api?page=2", down()),
        ],
    )
    .await;
    assert_eq!((feed.postings.len(), feed.complete), (1, false));
    let host = "www.arbeitnow.com".to_owned();
    assert_eq!(
        feed.problem,
        Some(SourceError::Status {
            host,
            status: 500,
            retry_after: None
        })
    );
}

/// Four jobs in pages of two. The second is withdrawn after the first page, so
/// the third moves up, and a page that started after the second would skip it.
/// The totals agree, so only the overlap shows that something moved.
#[tokio::test]
async fn a_job_that_moves_up_between_pages_is_not_closed() {
    let smart = |ids: &[u32], total: usize| {
        let posting = |id| {
            format!(r#"{{"id":"{id}","name":"Job {id}","company":{{"identifier":"NorthMill"}}}}"#)
        };
        let content: Vec<String> = ids.iter().map(posting).collect();
        ok(&format!(
            r#"{{"totalFound":{total},"content":[{}]}}"#,
            content.join(",")
        ))
    };
    let lever = |ids: &[u32]| {
        let posting = |id| {
            format!(
                r#"{{"id":"{id}","text":"Job {id}","hostedUrl":"https://jobs.lever.co/brightwire/{id}"}}"#
            )
        };
        ok(&format!(
            "[{}]",
            ids.iter().map(posting).collect::<Vec<_>>().join(",")
        ))
    };
    let teamtailor = |ids: &[u32]| {
        let item = |id| {
            format!(
                "<item><guid>{id}</guid><title>Job {id}</title><link>https://a.example/{id}</link></item>"
            )
        };
        ok(&format!(
            "<rss><channel>{}</channel></rss>",
            ids.iter().map(item).collect::<String>()
        ))
    };
    let smart_path = |offset| {
        format!(
            "/api.smartrecruiters.com/v1/companies/northmill/postings?limit=100&offset={offset}"
        )
    };
    let lever_path =
        |skip| format!("/api.lever.co/v0/postings/brightwire?mode=json&skip={skip}&limit=100");
    let teamtailor_path =
        |offset| format!("/fjordclinic.teamtailor.com/jobs.rss?offset={offset}&per_page=100");
    for (key, host, pages) in [
        (
            "smartrecruiters:northmill",
            "api.smartrecruiters.com",
            vec![
                (smart_path(0), smart(&[1, 2], 4)),
                (smart_path(1), smart(&[3, 4], 3)),
            ],
        ),
        (
            "lever:brightwire",
            "api.lever.co",
            vec![
                (lever_path(0), lever(&[1, 2])),
                (lever_path(1), lever(&[3, 4])),
                (lever_path(2), lever(&[4])),
            ],
        ),
        (
            "teamtailor:fjordclinic",
            "fjordclinic.teamtailor.com",
            vec![
                (teamtailor_path(0), teamtailor(&[1, 2])),
                (teamtailor_path(1), teamtailor(&[3, 4])),
                (teamtailor_path(2), teamtailor(&[4])),
            ],
        ),
    ] {
        let routes = pages
            .into_iter()
            .map(|(path, answer)| (&*path.leak(), vec![answer]));
        let found = read(key, routes).await;
        let ids: Vec<&str> = found
            .postings
            .iter()
            .map(|posting| posting.external_id.as_str())
            .collect();
        assert_eq!(
            ids,
            ["1", "2", "3", "4"],
            "{key}: the overlap also finds the job that moved"
        );
        assert!(!found.complete, "{key}");
        assert_eq!(
            found.problem,
            Some(SourceError::Shortened {
                host: host.to_owned()
            }),
            "{key}"
        );
    }
}

#[tokio::test]
async fn a_board_that_ends_early_is_not_complete() {
    let empty = ok(r#"{"offset":2,"limit":2,"totalFound":3,"content":[]}"#);
    let read = read(
        "smartrecruiters:northmill",
        [
            (SMART_1, vec![fixture!("smartrecruiters-1")]),
            (SMART_2, vec![empty]),
        ],
    )
    .await;
    assert_eq!((read.postings.len(), read.complete), (2, false));
    assert_eq!(
        read.problem,
        Some(SourceError::Shortened {
            host: "api.smartrecruiters.com".to_owned()
        })
    );
}

#[tokio::test]
async fn pay_is_taken_from_its_own_field() {
    async fn pay(
        key: &str,
        path: &'static str,
        answer: (u16, &'static str, String),
        rest: &'static str,
    ) -> Option<String> {
        read(key, [(path, vec![answer]), (rest, vec![ok("[]")])])
            .await
            .postings
            .remove(0)
            .pay
    }
    let lever = "/api.lever.co/v0/postings/brightwire?mode=json&skip=0&limit=100";
    let lever_end = "/api.lever.co/v0/postings/brightwire?mode=json&skip=1&limit=100";
    let ashby = "/api.ashbyhq.com/posting-api/job-board/tidy%20books?includeCompensation=true";
    let offers = "/canalpress.recruitee.com/api/offers/";
    for (got, want) in [
        (
            pay("lever:brightwire", lever, fixture!("lever"), lever_end).await,
            "EUR 38,000.00 to 42,000.50 a year",
        ),
        (
            pay("ashby:tidy books", ashby, fixture!("ashby"), "").await,
            "EUR 32,000 to 36,000 a year",
        ),
        (
            pay("recruitee:canalpress", offers, fixture!("recruitee"), "").await,
            "EUR 3,300 to 3,900 a month",
        ),
        (
            pay("remotive", REMOTIVE, fixture!("remotive"), "").await,
            "$75k - $95k",
        ),
    ] {
        assert_eq!(got.as_deref(), Some(want));
    }
}

#[tokio::test]
async fn greenhouse_pay_is_never_off_by_a_factor() {
    for (ranges, want) in [
        (
            r#"[{"min_cents":8000000,"max_cents":9000000,"currency_type":"USD","title":"Pay Range"}]"#,
            Some("USD 80,000 to 90,000"),
        ),
        (
            r#"[{"min_cents":17178000,"max_cents":25767100,"currency_type":"JPY","title":"Annual"}]"#,
            Some("Annual: JPY 17,178,000 to 25,767,100"),
        ),
        (
            r#"[{"min_cents":900,"max_cents":1000,"currency_type":"USD","title":"Zone 1"},{"min_cents":800,"max_cents":900,"currency_type":"USD","title":"Zone 2"}]"#,
            Some("Zone 1: USD 9 to 10; Zone 2: USD 8 to 9"),
        ),
        // Whether these are cents is not known.
        (
            r#"[{"min_cents":500000,"max_cents":600000,"currency_type":"RWF","title":"Monthly"}]"#,
            None,
        ),
        ("[]", None),
        ("null", None),
        // A strange pay field does not cost the posting.
        (r#"{"odd":true}"#, None),
        (r#"[{"min_cents":"many"}]"#, None),
    ] {
        let body = format!(
            r#"{{"jobs":[{{"id":2,"title":"Baker","absolute_url":"https://a.example/2","pay_input_ranges":{ranges}}}]}}"#
        );
        let found = read("greenhouse:maplewood", [(GREENHOUSE, vec![ok(&body)])]).await;
        assert_eq!(found.postings[0].pay.as_deref(), want, "{ranges}");
        assert!(found.complete);
    }
}

#[tokio::test]
async fn recruitee() {
    let path = "/canalpress.recruitee.com/api/offers/";
    let read = read(
        "recruitee:canalpress",
        [(path, vec![fixture!("recruitee")])],
    )
    .await;
    assert!(read.complete);
    let job = &read.postings[0];
    assert_eq!(
        (job.external_id.as_str(), job.workplace),
        ("2894072", Some(Workplace::Hybrid))
    );
    assert_eq!(job.description, "Edit stories.\n\n- A sharp eye");
}

#[tokio::test]
async fn a_recruitee_board_that_wants_a_token_says_it_is_no_longer_public() {
    let server = Server::start([(
        "/canalpress.recruitee.com/api/offers/",
        vec![(401, "", String::new())],
    )])
    .await;
    let error = server
        .client()
        .read(&board("recruitee:canalpress"), None)
        .await
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "canalpress.recruitee.com refused to share this board; it may no longer be public"
    );
    assert_eq!(server.asked().len(), 1, "a refusal is not retried");
}

const TEAMTAILOR: &str = "/fjordclinic.teamtailor.com/jobs.rss?offset=0&per_page=100";
const TEAMTAILOR_END: &str = "/fjordclinic.teamtailor.com/jobs.rss?offset=1&per_page=100";

#[tokio::test]
async fn teamtailor() {
    let end = ok(
        "<rss><channel><title>Fjord Clinic</title><item><guid>0c1</guid><title>Night receptionist</title>\
         <link>https://fjordclinic.teamtailor.com/jobs/1</link></item></channel></rss>",
    );
    let first = ok(include_str!("../../tests/fixtures/teamtailor.xml"));
    let read = read(
        "teamtailor:fjordclinic",
        [(TEAMTAILOR, vec![first]), (TEAMTAILOR_END, vec![end])],
    )
    .await;
    assert!(read.complete);
    let [physio, night] = &read.postings[..] else {
        panic!("two postings")
    };
    assert_eq!(
        (physio.company.as_str(), physio.title.as_str()),
        ("Fjord Clinic & Care", "Physiotherapist, 80%")
    );
    assert_eq!(
        (physio.location.as_str(), physio.workplace),
        ("Bergen, Norway; Oslo, Norway", Some(Workplace::OnSite))
    );
    assert_eq!(physio.posted_on, Some("2026-12-18".parse().unwrap()));
    assert_eq!(physio.description, "Join us\n\nHelp people & move.");
    assert_eq!((night.location.as_str(), night.workplace), ("", None));
}

#[tokio::test]
async fn teamtailor_without_a_feed_or_with_a_broken_one_fails() {
    for body in [
        "<html><body>hi</body></html>",
        "<rss><channel><item>",
        "not xml",
        "",
    ] {
        let server = Server::start([(TEAMTAILOR, vec![ok(body)])]).await;
        let error = server
            .client()
            .read(&board("teamtailor:fjordclinic"), None)
            .await;
        assert!(
            matches!(error, Err(SourceError::Format { .. })),
            "{body}: {error:?}"
        );
    }
}

#[tokio::test]
async fn an_employer_without_jobs_is_never_taken_for_a_complete_board() {
    let none = || {
        vec![ok(
            r#"{"offset":0,"limit":100,"totalFound":0,"content":[]}"#,
        )]
    };
    let departments = "/api.smartrecruiters.com/v1/companies/northmill/departments";
    let gone = Server::start([(SMART_1, none())]).await;
    let error = gone
        .client()
        .read(&board("smartrecruiters:northmill"), None)
        .await;
    assert_eq!(
        error,
        Err(SourceError::NotFound {
            board: "smartrecruiters:northmill".to_owned()
        })
    );

    // The name is known, or the check itself fails: nothing is certain.
    for check in [
        ok(r#"{"totalFound":0,"content":[]}"#),
        (500, "", String::new()),
    ] {
        let empty = read(
            "smartrecruiters:northmill",
            [(SMART_1, none()), (departments, vec![check])],
        )
        .await;
        assert_eq!((empty.postings.len(), empty.complete), (0, false));
        let problem = empty.problem.expect("a problem").to_string();
        assert!(
            problem.contains("no openings now") && problem.contains("link may be wrong"),
            "{problem}"
        );
    }
}

#[tokio::test]
async fn a_feed_that_is_cut_short_says_so() {
    let shortened = |host: &str| {
        Some(SourceError::Shortened {
            host: host.to_owned(),
        })
    };
    // It never ends.
    let endless = read(
        "arbeitnow",
        [(
            "/www.arbeitnow.com/api/job-board-api?page=*",
            vec![fixture!("arbeitnow-1")],
        )],
    )
    .await;
    assert_eq!((endless.postings.len(), endless.complete), (1, false));
    assert_eq!(endless.problem, shortened("www.arbeitnow.com"));
    // It gives the same page again and again.
    let server = Server::start([("/jobicy.com/api/jobs*", vec![fixture!("jobicy-1")])]).await;
    let stuck = server.client().read(&Board::Jobicy, None).await.unwrap();
    assert_eq!(
        (stuck.postings.len(), stuck.problem),
        (1, shortened("jobicy.com"))
    );
    assert_eq!(server.asked().len(), 2);
    // Some of its postings cannot be read.
    let good = r#"{"id":1,"url":"https://remotive.com/1","title":"Cook","company_name":"Lantern"}"#;
    let partly = read(
        "remotive",
        [(
            REMOTIVE,
            vec![ok(&format!(r#"{{"jobs":[{good},{{"id":2}},7]}}"#))],
        )],
    )
    .await;
    let host = "remotive.com".to_owned();
    assert_eq!(
        (partly.postings.len(), partly.problem),
        (1, Some(SourceError::SomeUnreadable { host, count: 2 }))
    );
}

#[tokio::test]
async fn feeds_follow_their_pages_and_never_claim_to_be_complete() {
    let remotive = read("remotive", [(REMOTIVE, vec![fixture!("remotive")])]).await;
    assert_eq!((remotive.postings.len(), remotive.complete), (1, false));
    assert_eq!(
        remotive.postings[0].description,
        "About\n\nPay people on time."
    );

    let arbeitnow = read(
        "arbeitnow",
        [
            (
                "/www.arbeitnow.com/api/job-board-api?page=1",
                vec![fixture!("arbeitnow-1")],
            ),
            (
                "/www.arbeitnow.com/api/job-board-api?page=2",
                vec![fixture!("arbeitnow-2")],
            ),
        ],
    )
    .await;
    assert_eq!(
        (arbeitnow.postings.len(), arbeitnow.complete),
        (2, false),
        "a repeated posting counts once"
    );
    assert_eq!(arbeitnow.postings[0].description, "Pflege mit Herz.");

    let jobicy = read(
        "jobicy",
        [
            ("/jobicy.com/api/jobs?count=100", vec![fixture!("jobicy-1")]),
            (
                "/jobicy.com/api/jobs?count=100&cursor=AwAB%2Bc%2Fd%3D",
                vec![fixture!("jobicy-2")],
            ),
        ],
    )
    .await;
    assert_eq!((jobicy.postings.len(), jobicy.complete), (2, false));
    assert_eq!(jobicy.postings[0].company, "Lantern & Co");
    assert_eq!(
        jobicy.postings[0].pay.as_deref(),
        Some("CAD 60,000 to 70,000 a year")
    );
    assert_eq!(jobicy.postings[1].pay, None);
    for feed in [remotive, arbeitnow, jobicy] {
        assert_eq!(feed.problem, None, "a whole feed is not a problem");
    }
}

#[tokio::test]
async fn an_unreadable_posting_is_not_hidden_behind_a_complete_read() {
    for broken in [
        r#"{"id":1}"#,
        r#"{"id":1,"title":" ","absolute_url":"https://a.example/"}"#,
        r#"{"id":1,"title":"Chef","absolute_url":"javascript:alert(1)"}"#,
        r#"{"id":1,"title":"Chef","absolute_url":"https://u:p@a.example/"}"#,
        r#"{"id":1,"title":"Chef","absolute_url":"https://10.0.0.1/"}"#,
    ] {
        let good = r#"{"id":2,"title":"Baker","absolute_url":"https://a.example/2"}"#;
        let body = format!(r#"{{"jobs":[{broken},{good}]}}"#);
        let found = read("greenhouse:maplewood", [(GREENHOUSE, vec![ok(&body)])]).await;
        assert_eq!(
            (found.postings.len(), found.complete),
            (1, false),
            "{broken}"
        );
        let host = "boards-api.greenhouse.io".to_owned();
        assert_eq!(
            found.problem,
            Some(SourceError::SomeUnreadable { host, count: 1 })
        );

        let server =
            Server::start([(GREENHOUSE, vec![ok(&format!(r#"{{"jobs":[{broken}]}}"#))])]).await;
        let error = server
            .client()
            .read(&board("greenhouse:maplewood"), None)
            .await;
        assert!(matches!(error, Err(SourceError::Format { .. })), "{broken}");
    }
}

#[tokio::test]
async fn an_empty_board_is_complete() {
    let found = read(
        "greenhouse:maplewood",
        [(GREENHOUSE, vec![ok(r#"{"jobs":[],"meta":{"total":0}}"#)])],
    )
    .await;
    assert_eq!((found.postings.len(), found.complete), (0, true));
}

#[tokio::test]
async fn busy_and_broken_servers_are_tried_again() {
    let server = Server::start([(
        GREENHOUSE,
        vec![
            (503, "", String::new()),
            (429, "Retry-After: 0\r\n", String::new()),
            fixture!("greenhouse"),
        ],
    )])
    .await;
    assert!(
        server
            .client()
            .read(&board("greenhouse:maplewood"), None)
            .await
            .unwrap()
            .complete
    );
    assert_eq!(server.asked().len(), 3);
}

#[tokio::test]
async fn retries_end() {
    let server = Server::start([(GREENHOUSE, vec![(502, "", String::new())])]).await;
    let error = server
        .client()
        .read(&board("greenhouse:maplewood"), None)
        .await;
    let host = "boards-api.greenhouse.io".to_owned();
    assert_eq!(
        error,
        Err(SourceError::Status {
            host,
            status: 502,
            retry_after: None
        })
    );
    assert_eq!(server.asked().len(), 3);
}

#[tokio::test]
async fn a_long_retry_after_is_reported_instead_of_waited_for() {
    let server = Server::start([(
        GREENHOUSE,
        vec![(429, "Retry-After: 3600\r\n", String::new())],
    )])
    .await;
    let error = server
        .client()
        .read(&board("greenhouse:maplewood"), None)
        .await;
    let host = "boards-api.greenhouse.io".to_owned();
    assert_eq!(
        error,
        Err(SourceError::RateLimited {
            host,
            retry_after: Some(Duration::from_secs(3600))
        })
    );
    assert_eq!(server.asked().len(), 1);
}

#[tokio::test]
async fn the_wait_a_service_asks_for_is_kept_with_the_error() {
    const HOURS: fn(u64) -> Option<Duration> = |hours| Some(Duration::from_hours(hours));
    for (status, headers, wait) in [
        (429, "Retry-After: 3600\r\n", HOURS(1)),
        (503, "Retry-After: 7200\r\n", HOURS(2)),
        (429, "Retry-After: 9999999\r\n", HOURS(24)),
        (429, "", None),
        (503, "Retry-After: 0\r\n", None),
        // Waiting does not open a closed door.
        (403, "Retry-After: 3600\r\n", None),
    ] {
        let server = Server::start([(GREENHOUSE, vec![(status, headers, String::new())])]).await;
        let error = server
            .client()
            .read(&board("greenhouse:maplewood"), None)
            .await
            .unwrap_err();
        assert_eq!(error.retry_after(), wait, "{status} {headers:?}");
    }
    // It is there too when only a later page was refused.
    let limited = vec![(429, "Retry-After: 3600\r\n", String::new())];
    let partly = read(
        "smartrecruiters:northmill",
        [
            (SMART_1, vec![fixture!("smartrecruiters-1")]),
            (SMART_2, limited),
        ],
    )
    .await;
    assert_eq!(
        (
            partly.postings.len(),
            partly.problem.and_then(|problem| problem.retry_after())
        ),
        (2, HOURS(1))
    );
}

#[tokio::test]
async fn redirects_to_unsafe_places_are_refused() {
    for target in [
        "http://127.0.0.1:9/",
        "https://127.0.0.1/",
        "https://192.168.1.1/",
        "http://a.example/",
        "https://localhost/",
    ] {
        let headers: &'static str = Box::leak(format!("Location: {target}\r\n").into_boxed_str());
        let server = Server::start([(GREENHOUSE, vec![(302, headers, String::new())])]).await;
        let error = server
            .client()
            .read(&board("greenhouse:maplewood"), None)
            .await;
        assert!(
            matches!(error, Err(SourceError::UnsafeRedirect { .. })),
            "{target}: {error:?}"
        );
        assert_eq!(server.asked().len(), 1);
    }
}

#[tokio::test]
async fn an_answer_that_is_too_large_is_refused() {
    let server = Server::start([(GREENHOUSE, vec![ok(&" ".repeat(300 * 1024))])]).await;
    let error = server
        .client()
        .read(&board("greenhouse:maplewood"), None)
        .await;
    assert!(
        matches!(error, Err(SourceError::TooLarge { .. })),
        "{error:?}"
    );
}

#[tokio::test]
async fn an_answer_that_is_not_json_is_a_format_error() {
    let server = Server::start([(GREENHOUSE, vec![ok("<html>secret</html>")])]).await;
    let error = server
        .client()
        .read(&board("greenhouse:maplewood"), None)
        .await
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "boards-api.greenhouse.io sent an answer JobHelm could not read"
    );
}

#[tokio::test]
async fn a_bad_name_is_refused_before_any_request() {
    let server = Server::start([]).await;
    let board = Board::Recruitee {
        slug: "evil.example/".to_owned(),
    };
    assert!(matches!(
        server.client().read(&board, None).await,
        Err(SourceError::InvalidSlug { .. })
    ));
    assert_eq!(server.asked().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_host_gets_two_requests_at_a_time() {
    let server = Server::start_slow(
        [(REMOTIVE, vec![fixture!("remotive")])],
        Duration::from_millis(30),
    )
    .await;
    let client = server.client();
    let reads: Vec<_> = (0..6)
        .map(|_| {
            let client = client.clone();
            tokio::spawn(async move { client.read(&Board::Remotive, None).await.unwrap() })
        })
        .collect();
    for read in reads {
        read.await.unwrap();
    }
    assert_eq!(server.asked().len(), 6);
    assert_eq!(server.busiest.lock().unwrap().1, 2);
}

#[test]
fn some_days_at_home_are_hybrid_work() {
    for (location, want) in [
        ("Leeds (2 days remote)", Some(Workplace::Hybrid)),
        ("Leeds (remote 2 days a week)", Some(Workplace::Hybrid)),
        ("Remote (1 day a week in office)", Some(Workplace::Hybrid)),
        ("Leeds (2 days WFH)", Some(Workplace::Hybrid)),
        ("Remote, 2 days in the office", Some(Workplace::Hybrid)),
        (
            "2 days a week work from home, Leeds",
            Some(Workplace::Hybrid),
        ),
        ("Remote, part-time", Some(Workplace::Remote)),
        ("Remote (4-day week)", Some(Workplace::Remote)),
        ("Remote 4 day week", Some(Workplace::Remote)),
        ("Remote, 3 days a week", Some(Workplace::Remote)),
        ("Remote - Day Shift", Some(Workplace::Remote)),
        ("Remote (travel 2 days a month)", Some(Workplace::Remote)),
        ("Leeds, 4 days a week", None),
        ("Leeds, 3 days a week remote", Some(Workplace::Hybrid)),
        ("Partially remote, Leeds", Some(Workplace::Hybrid)),
        ("Partly remote - UK", Some(Workplace::Hybrid)),
        ("Hybrid Remote - Leeds, UK", Some(Workplace::Hybrid)),
        ("Remote - UK", Some(Workplace::Remote)),
        ("Leeds (on-site)", Some(Workplace::OnSite)),
        ("Leeds", None),
    ] {
        assert_eq!(super::workplace_in(location), want, "{location}");
    }
}
