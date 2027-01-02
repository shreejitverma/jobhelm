//! What the commands print and do.

#![allow(
    clippy::unwrap_used,
    reason = "a panic in a test helper is the failure report"
)]

mod common;

use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener},
    path::Path,
    process::ExitCode,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use clap::Parser;
use common::{
    BOARD_FAILED, CV, FakeSecrets, FakeServices, PASSWORD, board_failed, board_read, posting, reply,
};
use jiff::Timestamp;
use jobhelm_app::{
    Kind, Problem,
    cli::{Cli, Parts, run},
    secrets::{Secret, Secrets},
};
use jobhelm_core::{ApplicationDraft, JobQuery, Signal, Stage, Store};
use jobhelm_mail::FolderRead;
use serde_json::json;

/// What was shown in a window.
static SHOWN: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Home {
    folder: tempfile::TempDir,
    services: Arc<FakeServices>,
    secrets: Arc<FakeSecrets>,
}

impl Home {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
            services: Arc::default(),
            secrets: Arc::default(),
        }
    }

    fn data(&self) -> std::path::PathBuf {
        self.folder.path().join("data")
    }

    fn file(&self, name: &str, content: &str) -> String {
        let path = self.folder.path().join(name);
        std::fs::write(&path, content).unwrap();
        path.to_str().unwrap().to_owned()
    }

    fn store(&self) -> Store {
        std::fs::create_dir_all(self.data()).unwrap();
        Store::open(&self.data().join("jobhelm.db")).unwrap()
    }

    async fn run(&self, arguments: &[&str]) -> Result<(String, bool), Problem> {
        self.run_with(arguments, |_| panic!("no command opens the browser"))
            .await
    }

    /// The output, and whether the command reported success.
    async fn run_with(
        &self,
        arguments: &[&str],
        open_browser: fn(&str) -> io::Result<()>,
    ) -> Result<(String, bool), Problem> {
        let data = self.data();
        let fixed = ["jobhelm", "--data-dir", data.to_str().unwrap()];
        let cli = Cli::try_parse_from(fixed.iter().chain(arguments)).unwrap();
        let secrets = self.secrets.clone();
        let parts = Parts {
            services: self.services.clone(),
            secrets: Box::new(move |folder| {
                assert!(folder.exists());
                Ok(secrets.clone())
            }),
            assets: |_| None,
            open_browser,
            show_problem: |text| SHOWN.lock().unwrap().push(text.to_owned()),
        };
        let mut out = Vec::new();
        let code = run(cli, parts, &mut out).await?;
        let good = format!("{code:?}") == format!("{:?}", ExitCode::SUCCESS);
        Ok((String::from_utf8(out).unwrap(), good))
    }
}

fn draft(company: &str) -> ApplicationDraft {
    ApplicationDraft {
        job_id: None,
        company: company.into(),
        role: "Nurse".into(),
        url: String::new(),
        stage: Stage::Applied,
        applied_on: None,
        next_action: "Call back".into(),
        next_action_on: Some("2026-06-12".parse().unwrap()),
        notes: String::new(),
        found_through: None,
        worked_there_before: false,
        cv_id: None,
    }
}

#[tokio::test]
async fn where_prints_the_path_and_creates_nothing() {
    let home = Home::new();
    let (out, _) = home.run(&["where"]).await.unwrap();
    assert_eq!(Path::new(out.trim()), home.data().join("jobhelm.db"));
    assert!(!home.data().exists());
}

#[cfg(unix)]
#[tokio::test]
async fn the_data_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    home.run(&["list"]).await.unwrap();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&home.data()), 0o700);
    assert_eq!(mode(&home.data().join("jobhelm.db")), 0o600);
}

#[tokio::test]
async fn list_and_export_show_applications_without_their_tricks() {
    let home = Home::new();
    let (out, _) = home.run(&["list"]).await.unwrap();
    assert_eq!(out, "You have no applications yet.\n");

    home.store()
        .add_application(&draft("=Acme\u{1b}[2J"), Timestamp::now())
        .unwrap();
    let (out, _) = home.run(&["list"]).await.unwrap();
    assert_eq!(
        out,
        "Applied     =Acme[2J, Nurse  Next: Call back (2026-06-12)\n"
    );
    let (out, _) = home.run(&["export"]).await.unwrap();
    assert!(out.starts_with("Company,Role,Stage,"));
    assert!(out.contains("\n'=Acme"));
}

#[tokio::test]
async fn backup_makes_a_copy_and_never_overwrites() {
    let home = Home::new();
    home.store()
        .add_application(&draft("Acme"), Timestamp::now())
        .unwrap();
    let copy = home.folder.path().join("copy.db");
    let arguments = ["backup", copy.to_str().unwrap()];
    let (out, _) = home.run(&arguments).await.unwrap();
    assert!(out.contains("Saved a copy"));
    assert_eq!(Store::open(&copy).unwrap().applications().unwrap().len(), 1);

    let before = std::fs::read(&copy).unwrap();
    let problem = home.run(&arguments).await.unwrap_err();
    assert!(problem.message.contains("already a file"));
    assert_eq!(std::fs::read(&copy).unwrap(), before);
}

#[tokio::test]
async fn restore_goes_back_and_says_where_the_rest_is() {
    let home = Home::new();
    home.store()
        .add_application(&draft("Then"), Timestamp::now())
        .unwrap();
    let copy = home.folder.path().join("copy.db");
    let copy = copy.to_str().unwrap();
    home.run(&["backup", copy]).await.unwrap();
    home.store()
        .add_application(&draft("Now"), Timestamp::now())
        .unwrap();
    let (out, _) = home.run(&["restore", copy]).await.unwrap();
    assert!(out.starts_with("Restored 1 application, 0 jobs, and 0 people.\n"));
    assert_eq!(home.store().applications().unwrap().len(), 1);
    let previous = out.trim().rsplit_once(" in ").unwrap().1;
    let previous = Store::open(Path::new(previous)).unwrap();
    assert_eq!(previous.applications().unwrap().len(), 2);

    let letter = home.file("letter.txt", "Dear Sam");
    let refused = home.run(&["restore", &letter]).await.unwrap_err();
    assert!(refused.message.contains("not a JobHelm backup"));
    let (licenses, _) = home.run(&["licenses"]).await.unwrap();
    assert!(licenses.contains("CC BY 4.0"));
}

/// Ways in which a disk or a crash spoils a file.
fn damage(data: &[u8]) -> [(&'static str, Vec<u8>); 4] {
    let with = |from: usize, to: usize, byte: u8| {
        let mut spoiled = data.to_vec();
        spoiled[from..to].fill(byte);
        spoiled
    };
    [
        ("letters at the start", with(0, 100, b'x')),
        ("nothing at the start", with(0, 4096, 0)),
        ("cut short", data[..data.len() / 2].to_vec()),
        ("damage further in", with(8192, data.len(), 0xff)),
    ]
}

#[tokio::test]
async fn a_backup_comes_back_when_the_data_is_damaged() {
    let home = Home::new();
    let mut store = home.store();
    for number in 0..300 {
        store
            .add_application(&draft(&format!("Then {number}")), Timestamp::now())
            .unwrap();
    }
    store.tidy_up().unwrap();
    drop(store);
    let backup = home.folder.path().join("my backup.db");
    let backup = backup.to_str().unwrap();
    home.run(&["backup", backup]).await.unwrap();
    let file = home.data().join("jobhelm.db");
    let good = std::fs::read(&file).unwrap();
    for (what, spoiled) in damage(&good) {
        let files_before = std::fs::read_dir(home.data()).unwrap().count();
        std::fs::write(&file, &spoiled).unwrap();

        let letter = home.file("letter.txt", "Dear Sam");
        let refused = home.run(&["restore", &letter]).await.unwrap_err();
        assert!(refused.message.contains("not a JobHelm backup"), "{what}");
        assert_eq!(std::fs::read(&file).unwrap(), spoiled, "{what}");

        let (out, _) = home.run(&["restore", backup]).await.unwrap();
        assert!(out.starts_with("Restored 300 applications"), "{what}");
        let line = out.lines().find(|line| line.contains("damaged")).unwrap();
        let kept = line.rsplit_once(" in ").unwrap().1;
        assert_eq!(std::fs::read(kept).unwrap(), spoiled, "{what}");
        assert_eq!(home.store().applications().unwrap().len(), 300, "{what}");
        let files_after = std::fs::read_dir(home.data()).unwrap().count();
        assert!(files_after > files_before, "{what}");
    }
}

#[tokio::test]
async fn a_start_with_damaged_data_says_how_to_bring_a_backup_back() {
    let home = Home::new();
    home.store().tidy_up().unwrap();
    let file = home.data().join("jobhelm.db");
    let good = std::fs::read(&file).unwrap();
    for (what, spoiled) in damage(&good).into_iter().take(3) {
        std::fs::write(&file, &spoiled).unwrap();
        for command in [&["--port", "0", "--no-open"][..], &["list"]] {
            let told = home.run(command).await.unwrap_err().message;
            assert!(told.contains(file.to_str().unwrap()), "{what}: {told}");
            assert!(told.contains("Nothing was deleted"), "{what}: {told}");
            let data = home.data().display().to_string();
            assert!(told.contains("--data-dir"), "{what}: {told}");
            assert!(told.contains(&data), "{what}: {told}");
            assert!(told.contains(" restore "), "{what}: {told}");
        }
        assert_eq!(std::fs::read(&file).unwrap(), spoiled, "{what}");
    }
}

#[tokio::test]
async fn refresh_reports_what_it_found_and_what_failed() {
    let home = Home::new();
    let (out, good) = home.run(&["refresh"]).await.unwrap();
    assert!(good && out.contains("no job boards yet"));

    let mut store = home.store();
    for key in ["greenhouse:acme", "greenhouse:globex"] {
        store
            .put(&format!("board:{key}"), &json!({ "company": null }))
            .unwrap();
    }
    drop(store);
    let boards = &home.services.boards;
    boards.lock().unwrap().extend([
        (
            "greenhouse:acme".to_owned(),
            Ok(board_read(&[posting("1", "Nurse")], true)),
        ),
        ("greenhouse:globex".to_owned(), Err(board_failed())),
    ]);
    let (out, good) = home.run(&["refresh"]).await.unwrap();
    assert_eq!(
        out,
        format!("Read 1 board. Found 1 new job.\nglobex: {BOARD_FAILED}\n")
    );
    assert!(!good);
}

#[tokio::test]
async fn mail_sync_reports_what_it_found() {
    let home = Home::new();
    let problem = home.run(&["mail", "sync"]).await.unwrap_err();
    assert_eq!(problem.message, "Add a mail account first.");

    let account = json!({ "address": "sam@mail.example", "host": "imap.x", "port": 993 });
    home.store()
        .put("mail_account:sam@mail.example", &account)
        .unwrap();
    home.secrets
        .set(
            "mail:sam@mail.example at imap.x:993",
            &Secret::new(PASSWORD),
        )
        .unwrap();
    *home.services.mail.lock().unwrap() = Ok(vec![FolderRead {
        folder: "INBOX".into(),
        replies: vec![reply("1", Signal::Offer)],
        read: 1,
        checkpoint: None,
        error: None,
    }]);
    let (out, good) = home.run(&["mail", "sync"]).await.unwrap();
    assert!(good);
    assert!(out.starts_with("Found 1 new message about"));
}

#[tokio::test]
async fn cv_check_explains_itself() {
    let home = Home::new();
    let cv = home.file("cv.txt", CV);
    let (out, _) = home.run(&["cv", "check", &cv]).await.unwrap();
    assert!(out.starts_with("Score: "));
    assert!(out.contains(" out of 100\nThis score is JobHelm's own guide."));
    assert!(out.contains("\n- There is almost no text here."));
    assert!(out.contains("\n  What to do: "));
    assert!(!out.contains("did not find"));
    let problem = home.run(&["cv", "check", "missing.pdf"]).await.unwrap_err();
    assert!(problem.message.contains("missing.pdf"));
}

#[tokio::test]
async fn cv_check_finds_the_job_in_a_file_or_behind_a_link() {
    let home = Home::new();
    let cv = home.file("cv.txt", CV);
    let job = home.file("job.txt", "You must know Excel and triage.");
    let check = async |job: &str| home.run(&["cv", "check", &cv, "--job", job]).await;
    let (out, _) = check(&job).await.unwrap();
    assert!(out.contains("Words found in your CV:\n- triage: "), "{out}");
    assert!(out.contains("This is about words, not about you."), "{out}");
    assert!(out.contains("Words JobHelm did not find: Excel\n"));

    // Two jobs that differ only at the end of the link, as on some boards.
    let mut twins = [posting("1", "Nurse"), posting("2", "Cook")];
    twins[0].url = "https://boards.example/acme?job=1".into();
    twins[1].url = "https://boards.example/acme?job=2".into();
    let mut only = posting("3", "Baker");
    only.description = "You must know QuickBooks.".into();
    twins[1].description = "You must know Excel.".into();
    let [nurse, cook] = twins;
    home.services.boards.lock().unwrap().insert(
        "greenhouse:acme".into(),
        Ok(board_read(&[nurse, cook, only], true)),
    );
    let found = check("https://boards.example/acme?job=2").await.unwrap().0;
    assert!(found.contains("Words JobHelm did not find: Excel"));
    let found = check("https://boards.example/acme/3/?from=a-friend").await;
    assert!(
        found
            .unwrap()
            .0
            .contains("Words JobHelm did not find: QuickBooks")
    );

    // A job that is stored is found by a shared link too, without reading its board.
    home.services.board_reads.lock().unwrap().clear();
    let mut stored = posting("6", "Porter");
    stored.description = "You must know SAP.".into();
    let mut store = Store::open(&home.data().join("jobhelm.db")).unwrap();
    store
        .record_board("greenhouse:acme", &[stored], true, Timestamp::now())
        .unwrap();
    let found = check("https://boards.example/acme/6?from=a-friend").await;
    assert!(found.unwrap().0.contains("Words JobHelm did not find: SAP"));
    assert!(home.services.board_reads.lock().unwrap().is_empty());

    for unknown in [
        "https://boards.example/acme?job=3",
        "https://news.example/1",
    ] {
        let problem = check(unknown).await.unwrap_err();
        assert!(problem.message.contains("could not find that job"));
    }

    // The employer's name is not a term that the CV lacks, from the board or the list.
    let mut baker = posting("4", "Baker");
    baker.company = "ACME".into();
    baker.description = "Requirements: experience with ACME and QuickBooks.".into();
    home.services
        .boards
        .lock()
        .unwrap()
        .insert("greenhouse:acme".into(), Ok(board_read(&[baker], true)));
    let found = check("https://boards.example/acme/4").await.unwrap().0;
    assert!(
        found.contains("Words JobHelm did not find: QuickBooks\n"),
        "{found}"
    );

    let mut driver = posting("7", "Driver");
    driver.company = "ACME".into();
    driver.description = "Requirements: experience with ACME and Salesforce.".into();
    // A job in the list is found without asking the board.
    home.store()
        .record_board("greenhouse:acme", &[driver], true, Timestamp::now())
        .unwrap();
    home.services.boards.lock().unwrap().clear();
    let found = check("https://boards.example/acme/7").await.unwrap().0;
    assert!(
        found.contains("Words JobHelm did not find: Salesforce\n"),
        "{found}"
    );
}

#[tokio::test]
async fn cv_check_reads_a_board_no_more_often_than_its_service_allows() {
    let home = Home::new();
    *home.services.min_interval.lock().unwrap() = Duration::from_hours(6);
    let cv = home.file("cv.txt", CV);
    let check = async |job: &str| home.run(&["cv", "check", &cv, "--job", job]).await;
    let reads = || home.services.board_reads.lock().unwrap().len();
    let mut baker = posting("1", "Baker");
    baker.description = "You must know QuickBooks.".into();
    home.services
        .boards
        .lock()
        .unwrap()
        .insert("greenhouse:acme".into(), Ok(board_read(&[baker], true)));

    for link in [
        "https://boards.example/acme/1?utm_source=a-friend",
        "https://boards.example/acme/1?utm_source=a-friend",
        "https://boards.example/acme/1",
    ] {
        let found = check(link).await.unwrap().0;
        assert!(
            found.contains("Words JobHelm did not find: QuickBooks"),
            "{link}"
        );
        assert_eq!(reads(), 1, "{link}");
    }
    let early = check("https://boards.example/acme/2").await.unwrap_err();
    assert!(early.message.contains("can be read again on "), "{early}");
    assert!(early.message.contains("text file"), "{early}");
    assert_eq!(reads(), 1);

    // Nobody watches this board, so its jobs are not in the list.
    let jobs = home.store().jobs(&JobQuery::default()).unwrap();
    assert_eq!(jobs.total, 0);

    home.services
        .boards
        .lock()
        .unwrap()
        .insert("greenhouse:globex".into(), Err(board_failed()));
    let link = "https://boards.example/globex/1";
    let problem = check(link).await.unwrap_err();
    assert_eq!(problem.message, BOARD_FAILED);
    let early = check(link).await.unwrap_err();
    assert!(early.message.contains("can be read again on "), "{early}");
    assert_eq!(reads(), 2);
}

/// Answers one request the way `answer` says, on a port of its own.
fn neighbour(answer: &'static str) -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 1024]);
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    port
}

/// Sends one request to a running copy, once it answers.
async fn ask(port: u16, method: &str, path: &str) -> String {
    ask_with(port, method, path, "{}").await
}

async fn ask_with(port: u16, method: &str, path: &str, body: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-JobHelm: 1\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    loop {
        let Ok(mut stream) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await else {
            tokio::time::sleep(Duration::from_millis(10)).await;
            continue;
        };
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        return answer;
    }
}

fn free_port() -> u16 {
    let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    free.local_addr().unwrap().port()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_start_opens_the_first_copy_only_for_the_same_data() {
    static OPENED: AtomicUsize = AtomicUsize::new(0);
    let (home, other) = (Home::new(), Home::new());
    let port = free_port();
    let number = port.to_string();
    let arguments = ["--port", number.as_str()];
    let first = ["--port", number.as_str(), "--no-open"];
    let later = async {
        ask(port, "GET", "/api/health").await;
        let second = home.run_with(&arguments, |url| {
            assert!(url.starts_with("http://127.0.0.1:"));
            OPENED.fetch_add(1, Ordering::SeqCst);
            Ok(())
        });
        let (out, good) = second.await.unwrap();
        assert!(good && out.contains("already running"));
        let problem = other.run(&arguments).await.unwrap_err();
        assert_eq!(problem.kind, Kind::Conflict);
        assert!(problem.message.contains("another data folder"), "{problem}");
        assert!(problem.message.contains("--port"), "{problem}");
        ask(port, "POST", "/api/quit").await;
    };
    let (ended, ()) = tokio::join!(home.run(&first), later);
    assert!(ended.unwrap().1);
    assert_eq!(OPENED.load(Ordering::SeqCst), 1);
    assert!(!other.data().exists(), "nothing was opened");
}

#[tokio::test]
async fn another_program_on_the_port_is_named_as_the_problem() {
    let port = neighbour("HTTP/1.1 200 OK\r\n\r\n<h1>Something else</h1>");
    let problem = Home::new()
        .run(&["--port", &port.to_string()])
        .await
        .unwrap_err();
    assert_eq!(problem.kind, Kind::Conflict);
    assert!(problem.message.contains("Another program is using port"));
}

#[tokio::test]
async fn a_browser_that_does_not_open_is_told_in_a_window_when_there_is_no_terminal() {
    let home = Home::new();
    let port = free_port();
    let number = port.to_string();
    for (arguments, windows) in [
        (vec!["--port", number.as_str()], 0),
        (vec!["--port", number.as_str(), "--in-background"], 1),
    ] {
        let run = home.run_with(&arguments, |_| Err(io::Error::other("no browser")));
        let (ended, _) = tokio::join!(run, ask(port, "POST", "/api/quit"));
        assert!(ended.unwrap().0.contains("could not open your browser"));
        let shown = SHOWN.lock().unwrap().clone();
        assert_eq!(shown.len(), windows, "{shown:?}");
        assert!(shown.iter().all(|text| text.contains(&number)));
    }
}

#[tokio::test]
async fn it_stops_cleanly_when_the_user_quits() {
    let home = Home::new();
    let port = free_port();
    let number = port.to_string();
    let arguments = ["--port", number.as_str(), "--no-open"];
    let (ended, answer) = tokio::join!(home.run(&arguments), ask(port, "POST", "/api/quit"));
    assert!(answer.starts_with("HTTP/1.1 204"), "{answer}");
    assert!(ended.unwrap().1);
    // Everything is in the one file.
    let left = home.data().join("jobhelm.db-wal");
    assert_eq!(std::fs::metadata(left).map_or(0, |file| file.len()), 0);
}

/// The tab that started it is gone, so nobody waits for the answer.
#[tokio::test]
async fn quitting_finishes_a_restore_that_waits_for_the_mail() {
    use tokio::io::AsyncWriteExt;
    let home = Home::new();
    let backup = home.folder.path().join("then.db");
    let now = Timestamp::now();
    {
        let mut store = home.store();
        store.add_application(&draft("Then"), now).unwrap();
        store.backup(&backup).unwrap();
        store.add_application(&draft("Now"), now).unwrap();
        let account =
            json!({ "address": "sam@mail.example", "host": "imap.mail.example", "port": 993 });
        store
            .put("mail_account:sam@mail.example", &account)
            .unwrap();
    }
    let secret = Secret::new(PASSWORD.to_owned());
    let name = "mail:sam@mail.example at imap.mail.example:993";
    home.secrets.set(name, &secret).unwrap();
    let gate = &home.services.mail_gate;
    gate.forget_permits(tokio::sync::Semaphore::MAX_PERMITS);
    let port = free_port();
    let number = port.to_string();
    let arguments = ["--port", number.as_str(), "--no-open"];
    let send = async |path: &str, body: &[u8]| {
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-JobHelm: 1\r\n\
             Content-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(body).await.unwrap();
        stream
    };
    let requests = async {
        ask(port, "GET", "/api/health").await;
        let mail = send("/api/mail/sync", b"").await;
        while home.services.mail_reads.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let restore = send("/api/restore", &std::fs::read(&backup).unwrap()).await;
        loop {
            let busy = ask(port, "POST", "/api/quit").await;
            assert!(busy.starts_with("HTTP/1.1 409"), "{busy}");
            if busy.contains("going back to your backup") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // Let the whole upload arrive before the tab is closed.
        tokio::time::sleep(Duration::from_millis(500)).await;
        drop((mail, restore));
        let body = r#"{"anyway":true}"#;
        let answer = ask_with(port, "POST", "/api/quit", body).await;
        assert!(answer.starts_with("HTTP/1.1 204"), "{answer}");
        tokio::time::sleep(Duration::from_millis(500)).await;
        gate.add_permits(1);
    };
    let (ended, ()) = tokio::join!(home.run(&arguments), requests);
    assert!(ended.unwrap().1);
    let left = home.store().applications().unwrap();
    let companies: Vec<&str> = left.iter().map(|one| one.draft.company.as_str()).collect();
    assert_eq!(companies, ["Then"]);
}

#[tokio::test]
async fn refresh_says_when_a_board_can_be_read_again() {
    let home = Home::new();
    *home.services.min_interval.lock().unwrap() = Duration::from_hours(6);
    home.services.boards.lock().unwrap().insert(
        "greenhouse:acme".into(),
        Ok(board_read(&[posting("1", "Nurse")], true)),
    );
    let watched = json!({ "company": "Acme" });
    home.store().put("board:greenhouse:acme", &watched).unwrap();
    home.run(&["refresh"]).await.unwrap();
    let (out, _) = home.run(&["refresh"]).await.unwrap();
    assert!(out.starts_with("1 board was left alone"), "{out}");
    assert!(out.contains("The next one can be read on "), "{out}");
}

#[tokio::test]
async fn copies_that_a_crash_left_behind_are_removed_at_the_next_start() {
    let home = Home::new();
    drop(home.store());
    let left = home.data().join(".jobhelm-restoring-1.db");
    let folder = home.data().join(".jobhelm-abc");
    std::fs::write(&left, "a copy").unwrap();
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("upload.db"), "a copy").unwrap();

    // Another copy of JobHelm is using such files now.
    let options = || {
        // Windows locks only a file that is open for reading or writing.
        std::fs::OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .to_owned()
    };
    let lock = options().open(home.data().join("jobhelm.lock")).unwrap();
    lock.lock_shared().unwrap();
    home.run(&["list"]).await.unwrap();
    assert!(left.exists() && folder.exists());
    drop(lock);
    home.run(&["list"]).await.unwrap();
    assert!(!left.exists() && !folder.exists());
    assert!(home.data().join("jobhelm.db").exists());
}
