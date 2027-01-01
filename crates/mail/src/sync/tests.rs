//! The whole sync against an in-process IMAP server.

use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use jobhelm_core::Signal;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, DuplexStream};

use super::*;
use crate::testing::trusting_anything;

const ME: &str = "me@example.test";
const PASSWORD: &str = "pass \"word\\";

#[derive(Clone)]
struct Mail {
    uid: u32,
    /// Day in January 2027, or before it when negative.
    day: i64,
    raw: String,
}

#[derive(Clone, Default)]
struct Mailbox {
    name: &'static str,
    attributes: &'static str,
    validity: u32,
    mail: Vec<Mail>,
    /// Messages that Gmail's search says were sent.
    sent: Vec<u32>,
}

/// How the server misbehaves.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Fault {
    #[default]
    None,
    /// Every sign-in is refused.
    SignIn,
    /// `EXAMINE` of this folder is refused.
    Refuse(&'static str),
    /// The connection ends when this folder is opened.
    HangUp(&'static str),
    /// `UID FETCH` is refused after the first message.
    RefuseFetch,
    /// The connection ends in the middle of a fetch.
    CutFetch,
    /// `UID SEARCH` ends the connection without an answer.
    CutSearch,
    /// The answer to a fetch is not IMAP, and holds private text.
    Garbage,
}

#[derive(Clone, Default)]
struct Server {
    folders: Arc<Mutex<Vec<Mailbox>>>,
    log: Arc<Mutex<Vec<String>>>,
    fault: Fault,
    is_gmail: bool,
}

fn mail(uid: u32, from: &str, subject: &str, body: &str) -> Mail {
    let raw = format!(
        "From: {from}\r\nSubject: {subject}\r\nMessage-ID: <m{uid}@x>\r\nDate: Sat, 9 Jan 2027 10:00:00 +0000\r\n\
         Content-Type: text/plain; charset=utf-8\r\nX-Private: yes\r\n\r\n{body}\r\n"
    );
    Mail { uid, day: 9, raw }
}

fn inbox(mail: Vec<Mail>) -> Mailbox {
    Mailbox {
        name: "INBOX",
        attributes: "",
        validity: 1,
        mail,
        sent: Vec::new(),
    }
}

impl Server {
    fn new(folders: Vec<Mailbox>) -> Self {
        Self {
            folders: Arc::new(Mutex::new(folders)),
            ..Self::default()
        }
    }

    fn with(mut self, fault: Fault) -> Self {
        self.fault = fault;
        self
    }

    fn change(&self, change: impl FnOnce(&mut Vec<Mailbox>)) {
        change(&mut self.folders.lock().unwrap());
    }

    fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    fn bodies(&self) -> Vec<String> {
        self.log()
            .into_iter()
            .filter(|line| line.contains("BODY.PEEK[]"))
            .collect()
    }

    async fn sync(
        &self,
        known: &HashMap<String, Checkpoint>,
        options: &SyncOptions,
    ) -> Vec<FolderRead> {
        self.try_sync(known, options).await.unwrap()
    }

    async fn try_sync(
        &self,
        known: &HashMap<String, Checkpoint>,
        options: &SyncOptions,
    ) -> Result<Vec<FolderRead>, MailError> {
        let now = "2027-01-10T12:00:00Z".parse().unwrap();
        sync_over(self, &account(), PASSWORD, known, options, now).await
    }

    async fn serve(self, stream: DuplexStream) {
        let mut stream = BufReader::new(stream);
        let _ = stream.write_all(b"* OK ready\r\n").await;
        let mut open = Mailbox::default();
        loop {
            let mut line = String::new();
            if stream.read_line(&mut line).await.unwrap_or(0) == 0 {
                return;
            }
            let (tag, command) = line.trim_end().split_once(' ').unwrap();
            self.log.lock().unwrap().push(command.to_owned());
            let Some(answer) = self.answer(tag, command, &mut open) else {
                return;
            };
            let (answer, hang_up) = match answer.strip_suffix("<CUT>") {
                Some(answer) => (answer, true),
                None => (answer.as_str(), false),
            };
            let _ = stream.write_all(answer.as_bytes()).await;
            if hang_up || command == "LOGOUT" {
                let _ = stream.shutdown().await;
                return;
            }
        }
    }

    /// The answer to one command; `None` hangs up.
    fn answer(&self, tag: &str, command: &str, open: &mut Mailbox) -> Option<String> {
        let folders = self.folders.lock().unwrap();
        let done = |text: String| Some(format!("{text}{tag} OK done\r\n"));
        if let Some(login) = command.strip_prefix("LOGIN ") {
            assert_eq!(login, r#""me@example.test" "pass \"word\\""#);
            return if self.fault == Fault::SignIn {
                Some(format!(
                    "{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n"
                ))
            } else {
                done(String::new())
            };
        }
        if command == "LIST \"\" \"*\"" {
            return done(folders.iter().fold(String::new(), |text, f| {
                text + &format!("* LIST ({}) \"/\" \"{}\"\r\n", f.attributes, f.name)
            }));
        }
        if command == "CAPABILITY" {
            let more = if self.is_gmail { " X-GM-EXT-1" } else { "" };
            return done(format!("* CAPABILITY IMAP4rev1 UNSELECT{more}\r\n"));
        }
        if let Some(name) = command.strip_prefix("EXAMINE ") {
            let name = name.trim_matches('"');
            if self.fault == Fault::HangUp(Box::leak(name.to_owned().into_boxed_str())) {
                return None;
            }
            if self.fault == Fault::Refuse(Box::leak(name.to_owned().into_boxed_str())) {
                return Some(format!("{tag} NO [NOPERM] Not\u{1b} allowed\r\n"));
            }
            open.clone_from(folders.iter().find(|folder| folder.name == name).unwrap());
            let next = open.mail.iter().map(|m| m.uid).max().unwrap_or(0) + 1;
            return done(format!(
                "* {} EXISTS\r\n* OK [UIDVALIDITY {}] ok\r\n* OK [UIDNEXT {next}] ok\r\n",
                open.mail.len(),
                open.validity
            ));
        }
        if let Some(criteria) = command.strip_prefix("UID SEARCH ") {
            if self.fault == Fault::CutSearch {
                return None;
            }
            let (criteria, left_out) = match criteria.strip_prefix("X-GM-RAW \"-in:sent\" ") {
                Some(criteria) => {
                    assert!(self.is_gmail, "only Gmail knows this search");
                    (criteria, open.sent.as_slice())
                }
                None => (criteria, &[][..]),
            };
            let uids: Vec<String> = search(open, criteria)
                .iter()
                .filter(|uid| !left_out.contains(uid))
                .map(u32::to_string)
                .collect();
            return done(format!("* SEARCH {}\r\n", uids.join(" ")));
        }
        if let Some(fetch) = command.strip_prefix("UID FETCH ") {
            return Some(self.fetch(tag, fetch, open));
        }
        assert_eq!(command, "LOGOUT", "an unexpected command");
        Some(format!("* BYE\r\n{tag} OK bye\r\n"))
    }

    fn fetch(&self, tag: &str, fetch: &str, open: &Mailbox) -> String {
        let (set, items) = fetch.split_once(' ').unwrap();
        let wanted = |uid: u32| {
            set.split(',').any(|range| {
                let (from, to) = range.split_once(':').unwrap_or((range, range));
                (from.parse::<u32>().unwrap()..=to.parse().unwrap()).contains(&uid)
            })
        };
        // A flag change of another message may arrive at any time.
        let mut text = "* 1 FETCH (FLAGS (\\Seen) UID 1)\r\n".to_owned();
        for m in open.mail.iter().filter(|m| wanted(m.uid)) {
            let (headers, _) = m.raw.split_once("\r\n\r\n").unwrap();
            let (section, data) = if items.contains("HEADER.FIELDS") {
                let kept = headers
                    .split("\r\n")
                    .filter(|line| !line.starts_with("X-") && !line.starts_with("Content-"));
                let data = kept.flat_map(|line| [line, "\r\n"]).collect::<String>() + "\r\n";
                ("BODY[HEADER.FIELDS (FROM SUBJECT DATE MESSAGE-ID)]", data)
            } else {
                // The start of a large message, when only that was asked for.
                let limit = items
                    .split_once("[]<0.")
                    .map(|(_, rest)| rest.trim_end_matches(">)").parse().unwrap());
                let end = limit.unwrap_or(usize::MAX).min(m.raw.len());
                (
                    if limit.is_some() {
                        "BODY[]<0>"
                    } else {
                        "BODY[]"
                    },
                    m.raw[..end].to_owned(),
                )
            };
            let received = Date::constant(2027, 1, 1)
                .saturating_add(Span::new().days(m.day - 1))
                .strftime("%d-%b-%Y")
                .to_string();
            let _ = write!(
                text,
                "* 1 FETCH (UID {} RFC822.SIZE {} INTERNALDATE \"{received} 10:00:00 +0000\" {section} {{{}}}\r\n{data})\r\n",
                m.uid,
                m.raw.len(),
                data.len()
            );
            match self.fault {
                Fault::RefuseFetch => return text + tag + " NO [LIMIT] Too much\r\n",
                Fault::CutFetch => return text + "<CUT>",
                Fault::Garbage => return "* 1 FETCH (UID oops private-words\r\n".to_owned(),
                _ => {}
            }
        }
        text + tag + " OK done\r\n"
    }
}

fn search(open: &Mailbox, criteria: &str) -> Vec<u32> {
    if let Some(first) = criteria
        .strip_prefix("UID ")
        .and_then(|rest| rest.strip_suffix(":*"))
    {
        let first: u32 = first.parse().unwrap();
        let found: Vec<u32> = open
            .mail
            .iter()
            .map(|m| m.uid)
            .filter(|uid| *uid >= first)
            .collect();
        // A real server answers "N:*" with the newest message even below N.
        return if found.is_empty() {
            open.mail.iter().map(|m| m.uid).max().into_iter().collect()
        } else {
            found
        };
    }
    let words: Vec<&str> = criteria.split(' ').collect();
    let day = |word: &str| {
        let date = Date::strptime("%d-%b-%Y", word).unwrap();
        i64::from(date.since(Date::constant(2027, 1, 1)).unwrap().get_days()) + 1
    };
    assert_eq!(words[0], "SINCE");
    let since = day(words[1]);
    let before = words.get(3).map_or(i64::MAX, |word| day(word));
    open.mail
        .iter()
        .filter(|m| (since..before).contains(&m.day))
        .map(|m| m.uid)
        .collect()
}

impl Dial for Server {
    type Stream = DuplexStream;

    fn dial(&self) -> impl Future<Output = Result<DuplexStream, MailError>> + Send {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        tokio::spawn(self.clone().serve(theirs));
        std::future::ready(Ok(ours))
    }
}

fn account() -> Account {
    Account {
        address: ME.to_owned(),
        host: "imap.example.test".to_owned(),
        port: 993,
    }
}

fn checkpoints(reads: &[FolderRead]) -> HashMap<String, Checkpoint> {
    reads
        .iter()
        .filter_map(|read| Some((read.folder.clone(), read.checkpoint.clone()?)))
        .collect()
}

fn subjects(reads: &[FolderRead]) -> Vec<&str> {
    reads
        .iter()
        .flat_map(|read| &read.replies)
        .map(|reply| reply.subject.as_str())
        .collect()
}

#[tokio::test]
async fn job_mail_is_read_and_nothing_else_is_downloaded_or_changed() {
    let server = Server::new(vec![inbox(vec![
        mail(
            1,
            "Maplewood Care <no-reply@greenhouse.io>",
            "Thanks!",
            "We received your application.",
        ),
        mail(2, "mum@family.example", "Dinner on Sunday", "private"),
        mail(3, "ME@example.test", "Re: Interview", "my own message"),
    ])]);
    let reads = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    let [read] = &reads[..] else {
        panic!("one folder")
    };
    assert_eq!((read.read, read.error.as_deref()), (3, None));
    assert_eq!(
        read.replies,
        [Reply {
            message_id: "m1@x".to_owned(),
            account: ME.to_owned(),
            from_name: "Maplewood Care".to_owned(),
            from_address: "no-reply@greenhouse.io".to_owned(),
            subject: "Thanks!".to_owned(),
            snippet: "We received your application.".to_owned(),
            received_at: "2027-01-09T10:00:00Z".parse().unwrap(),
            signal: Signal::Received,
        }]
    );
    assert_eq!(server.bodies(), ["UID FETCH 1 (UID BODY.PEEK[])"]);
    let log = server.log();
    for command in &log {
        let reads_only = [
            "LOGIN ",
            "LIST ",
            "EXAMINE ",
            "UID SEARCH ",
            "UID FETCH ",
            "LOGOUT",
        ];
        assert!(
            reads_only
                .iter()
                .any(|allowed| command.starts_with(allowed)),
            "{command}"
        );
        assert!(
            !command.contains("BODY["),
            "only BODY.PEEK leaves mail unread: {command}"
        );
    }
    assert_eq!(log.last().map(String::as_str), Some("LOGOUT"));
}

#[tokio::test]
async fn a_second_sync_reads_only_what_is_new() {
    let server = Server::new(vec![inbox(vec![mail(
        1,
        "a@acme.example",
        "Interview invitation",
        "x",
    )])]);
    let first = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    let want = Checkpoint {
        uid_validity: 1,
        last_uid: 1,
        since: "2026-12-11".parse().unwrap(),
        companies: Vec::new(),
    };
    assert_eq!(first[0].checkpoint, Some(want));

    let again = server
        .sync(&checkpoints(&first), &SyncOptions::default())
        .await;
    assert_eq!(
        (again[0].read, again[0].replies.len()),
        (0, 0),
        "the newest message is not repeated"
    );
    assert_eq!(server.bodies().len(), 1);

    server.change(|folders| {
        folders[0]
            .mail
            .push(mail(2, "a@acme.example", "Job offer", "y"));
    });
    let third = server
        .sync(&checkpoints(&again), &SyncOptions::default())
        .await;
    assert_eq!(subjects(&third), ["Job offer"]);
    assert_eq!(third[0].checkpoint.as_ref().unwrap().last_uid, 2);
}

#[tokio::test]
async fn a_renumbered_folder_is_read_again_with_the_same_ids() {
    let server = Server::new(vec![inbox(vec![mail(
        7,
        "a@acme.example",
        "Interview invitation",
        "x",
    )])]);
    let first = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    server.change(|folders| {
        folders[0].validity = 2;
        folders[0].mail[0].uid = 1;
    });
    let second = server
        .sync(&checkpoints(&first), &SyncOptions::default())
        .await;
    assert_eq!(second[0].replies, first[0].replies);
    assert_eq!(
        second[0]
            .checkpoint
            .as_ref()
            .map(|c| (c.uid_validity, c.last_uid)),
        Some((2, 1))
    );
}

#[tokio::test]
async fn a_renumbered_folder_is_read_from_the_first_day_that_was_read() {
    let known = mail(7, "a@acme.example", "Interview", "x");
    let server = Server::new(vec![inbox(vec![known])]);
    let first = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    let since = first[0].checkpoint.as_ref().unwrap().since;
    server.change(|folders| {
        let mut missed = mail(2, "a@acme.example", "Job offer", "y");
        missed.day = 20;
        folders[0].validity = 2;
        folders[0].mail[0].uid = 1;
        folders[0].mail.push(missed);
    });
    // By now, thirty days back no longer reach the offer.
    let later = "2027-03-01T12:00:00Z".parse().unwrap();
    let known = checkpoints(&first);
    let options = SyncOptions::default();
    let second = sync_over(&server, &account(), PASSWORD, &known, &options, later)
        .await
        .unwrap();
    assert_eq!(subjects(&second), ["Interview", "Job offer"]);
    assert_eq!(second[0].checkpoint.as_ref().unwrap().since, since);
}

#[tokio::test]
async fn more_days_later_reach_further_back_without_repeating() {
    let mut old = mail(1, "a@acme.example", "Interview in November", "x");
    old.day = -37;
    let new = mail(2, "a@acme.example", "Interview in January", "y");
    let server = Server::new(vec![inbox(vec![old, new])]);
    let first = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    assert_eq!(subjects(&first), ["Interview in January"]);
    let more = SyncOptions {
        days: 60,
        ..SyncOptions::default()
    };
    let second = server.sync(&checkpoints(&first), &more).await;
    assert_eq!(subjects(&second), ["Interview in November"]);
    assert_eq!(
        second[0].checkpoint.as_ref().unwrap().since,
        "2026-11-11".parse().unwrap()
    );
    let third = server
        .sync(&checkpoints(&second), &SyncOptions::default())
        .await;
    assert_eq!(
        third[0].checkpoint, second[0].checkpoint,
        "fewer days never forget what was read"
    );
}

fn two_folders() -> Vec<Mailbox> {
    let mut jobs = inbox(vec![mail(1, "b@beta.example", "Interview two", "y")]);
    jobs.name = "Jobs";
    vec![
        inbox(vec![mail(1, "a@acme.example", "Interview one", "x")]),
        jobs,
    ]
}

#[tokio::test]
async fn a_folder_that_fails_does_not_stop_the_others() {
    for (fault, error, connections) in [
        (
            Fault::Refuse("INBOX"),
            "the mail server answered: Not allowed",
            1,
        ),
        (
            Fault::HangUp("INBOX"),
            "the connection to the mail server was lost",
            2,
        ),
    ] {
        let server = Server::new(two_folders()).with(fault);
        let reads = server.sync(&HashMap::new(), &SyncOptions::default()).await;
        assert_eq!(reads[0].error.as_deref(), Some(error));
        assert_eq!(
            (reads[0].checkpoint.clone(), reads[0].replies.len()),
            (None, 0)
        );
        assert_eq!(subjects(&reads), ["Interview two"]);
        assert!(reads[1].checkpoint.is_some());
        assert_eq!(
            server
                .log()
                .iter()
                .filter(|line| line.starts_with("LOGIN"))
                .count(),
            connections
        );

        // Repaired, the folder is read in full.
        let fixed = Server::new(two_folders());
        let reads = fixed
            .sync(&checkpoints(&reads), &SyncOptions::default())
            .await;
        assert_eq!(subjects(&reads), ["Interview one"]);
    }
}

#[tokio::test]
async fn a_read_cut_short_gives_no_checkpoint() {
    let mails = vec![
        mail(1, "a@acme.example", "Interview one", "private-words"),
        mail(2, "a@acme.example", "Interview two", "x"),
    ];
    for (fault, error) in [
        (Fault::RefuseFetch, "the mail server answered: Too much"),
        (
            Fault::CutFetch,
            "the connection to the mail server was lost",
        ),
        (
            Fault::CutSearch,
            "the connection to the mail server was lost",
        ),
        (
            Fault::Garbage,
            "the mail server sent an answer JobHelm could not read",
        ),
    ] {
        let server = Server::new(vec![inbox(mails.clone())]).with(fault);
        let reads = server.sync(&HashMap::new(), &SyncOptions::default()).await;
        assert_eq!(reads[0].error.as_deref(), Some(error));
        assert_eq!(
            (reads[0].checkpoint.clone(), reads[0].replies.len()),
            (None, 0)
        );
    }
}

#[tokio::test]
async fn a_refused_sign_in_says_what_to_do() {
    let server = Server::new(two_folders()).with(Fault::SignIn);
    let error = server
        .try_sync(&HashMap::new(), &SyncOptions::default())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("use an app password"), "{error}");
    assert!(
        !format!("{error:?}").contains("word\\"),
        "the password is never repeated"
    );
    assert_eq!(
        test_login_over(&server, &account(), PASSWORD).await,
        Err(error)
    );
}

#[tokio::test]
async fn gmail_is_read_once_through_all_mail() {
    let folder = |name, attributes| Mailbox {
        name,
        attributes,
        ..inbox(vec![mail(1, "a@acme.example", "Interview", "x")])
    };
    let server = Server::new(vec![
        folder("INBOX", "\\HasNoChildren"),
        folder("[Gmail]", "\\HasChildren \\Noselect"),
        folder("[Gmail]/All Mail", "\\All \\HasNoChildren"),
        folder("[Gmail]/Sent Mail", "\\HasNoChildren \\Sent"),
        folder("[Gmail]/Spam", "\\HasNoChildren \\Junk"),
    ]);
    let names = |reads: Vec<FolderRead>| {
        reads
            .into_iter()
            .map(|read| read.folder)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(server.sync(&HashMap::new(), &SyncOptions::default()).await),
        ["[Gmail]/All Mail"]
    );
    let spam = SyncOptions {
        include_spam: true,
        ..SyncOptions::default()
    };
    assert_eq!(
        names(server.sync(&HashMap::new(), &spam).await),
        ["[Gmail]/All Mail", "[Gmail]/Spam"]
    );
    assert_eq!(
        test_login_over(&server, &account(), PASSWORD)
            .await
            .unwrap(),
        ["[Gmail]/All Mail"]
    );
}

#[tokio::test]
async fn mail_the_user_sent_from_another_address_is_not_a_reply() {
    let all_mail = || Mailbox {
        name: "[Gmail]/All Mail",
        attributes: "\\All \\HasNoChildren",
        sent: vec![2, 4],
        ..inbox(vec![
            mail(1, "a@acme.example", "Interview", "x"),
            mail(2, "Me <m.e@alias.example>", "Application for Nurse", "private"),
        ])
    };
    let mut server = Server::new(vec![all_mail()]);
    server.is_gmail = true;
    let first = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    assert_eq!(subjects(&first), ["Interview"]);
    assert_eq!(server.bodies().len(), 1, "sent mail is never downloaded");

    server.change(|folders| {
        folders[0].mail.extend([
            mail(3, "a@acme.example", "Job offer", "y"),
            mail(4, "Me <m.e@alias.example>", "Re: Job offer", "private"),
        ]);
    });
    let second = server
        .sync(&checkpoints(&first), &SyncOptions::default())
        .await;
    assert_eq!(subjects(&second), ["Job offer"]);
    assert_eq!(second[0].checkpoint.as_ref().unwrap().last_uid, 4);

    // A server that cannot tell is still read.
    let other = Server::new(vec![all_mail()]);
    let reads = other.sync(&HashMap::new(), &SyncOptions::default()).await;
    assert_eq!(reads[0].error, None);
    assert_eq!(reads[0].read, 2);
}

#[tokio::test]
async fn an_account_without_folders_is_an_error() {
    let server = Server::new(Vec::new());
    assert_eq!(
        server
            .try_sync(&HashMap::new(), &SyncOptions::default())
            .await,
        Err(MailError::NoFolders)
    );
}

#[tokio::test]
async fn a_tracked_company_is_recognised_by_name() {
    let server = Server::new(vec![inbox(vec![
        mail(
            1,
            "Initech People <x@initech.example>",
            "Your documents",
            "x",
        ),
        mail(2, "x@other.example", "Initechnology weekly", "y"),
    ])]);
    let options = SyncOptions {
        companies: vec!["Initech".to_owned()],
        ..SyncOptions::default()
    };
    assert_eq!(
        subjects(&server.sync(&HashMap::new(), &options).await),
        ["Your documents"]
    );
}

#[tokio::test]
async fn mail_from_before_a_company_was_added_is_found_later() {
    let mut early = mail(1, "x@initech.example", "Initech: your documents", "early");
    early.day = -15;
    let mut before = mail(2, "x@initech.example", "Initech: older still", "before");
    before.day = -40;
    let server = Server::new(vec![inbox(vec![
        early,
        before,
        mail(3, "a@acme.example", "Interview invitation", "known"),
        mail(4, "friend@mail.example", "Dinner", "private"),
    ])]);
    let with = |names: &[&str]| SyncOptions {
        companies: names.iter().map(|name| (*name).to_owned()).collect(),
        ..SyncOptions::default()
    };
    let first = server.sync(&HashMap::new(), &with(&["Acme"])).await;
    assert_eq!(subjects(&first), ["Interview invitation"]);

    // Long after, when thirty days back no longer reach the message.
    let later = "2027-03-01T12:00:00Z".parse().unwrap();
    let options = with(&["ACME", "Initech"]);
    let known = checkpoints(&first);
    let second = sync_over(&server, &account(), PASSWORD, &known, &options, later)
        .await
        .unwrap();
    assert_eq!(subjects(&second), ["Initech: your documents"]);
    assert_eq!(second[0].read, 0, "no message is new");
    assert_eq!(
        server.bodies().len(),
        2,
        "no other message is downloaded, now or again"
    );

    // Once found, the older mail is left alone.
    let third = server.sync(&checkpoints(&second), &options).await;
    assert_eq!((third[0].read, third[0].replies.len()), (0, 0));
    let searches = |server: &Server| {
        let log = server.log();
        log.iter().filter(|line| line.contains("SINCE")).count()
    };
    assert_eq!(searches(&server), 2);
}

#[tokio::test]
async fn mail_from_the_own_domain_of_a_company_is_found_now_and_later() {
    let server = Server::new(vec![inbox(vec![
        mail(1, "Jane Doe <jane@initech.example>", "Tuesday at 10?", "x"),
        mail(2, "Jane Doe <jane@gmail.com>", "Tuesday at 10?", "private"),
    ])]);
    let options = SyncOptions {
        companies: vec!["Initech Ltd".to_owned()],
        ..SyncOptions::default()
    };
    let now = server.sync(&HashMap::new(), &options).await;
    assert_eq!(now[0].replies.len(), 1);
    assert_eq!(now[0].replies[0].from_address, "jane@initech.example");

    let before = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    assert_eq!(subjects(&before), Vec::<&str>::new());
    let later = server.sync(&checkpoints(&before), &options).await;
    assert_eq!(later[0].replies, now[0].replies);
}

#[tokio::test]
async fn a_search_for_a_new_company_that_fails_is_done_again() {
    let server = Server::new(vec![inbox(vec![mail(
        1,
        "x@initech.example",
        "Initech: your documents",
        "x",
    )])]);
    let first = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    let options = SyncOptions {
        companies: vec!["Initech".to_owned()],
        ..SyncOptions::default()
    };
    let known = checkpoints(&first);
    let cut = server.clone().with(Fault::CutFetch);
    let second = cut.sync(&known, &options).await;
    assert_eq!(second[0].checkpoint, None);
    assert!(second[0].error.is_some());
    let third = server.sync(&known, &options).await;
    assert_eq!(subjects(&third), ["Initech: your documents"]);
}

#[test]
fn a_checkpoint_from_before_companies_were_kept_still_opens() {
    let json = r#"{"uid_validity":1,"last_uid":42,"since":"2026-12-11"}"#;
    let checkpoint: Checkpoint = serde_json::from_str(json).unwrap();
    assert_eq!(checkpoint.companies, Vec::<String>::new());
}

#[tokio::test]
async fn only_the_start_of_a_large_message_is_downloaded() {
    let body = format!(
        "We would like to invite you to an interview. {}",
        "x".repeat(400_000)
    );
    let server = Server::new(vec![inbox(vec![mail(
        1,
        "a@acme.example",
        "Interview",
        &body,
    )])]);
    let reads = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    assert_eq!(server.bodies(), ["UID FETCH 1 (UID BODY.PEEK[]<0.262144>)"]);
    assert_eq!(reads[0].replies[0].signal, Signal::Interview);
    assert_eq!(reads[0].replies[0].snippet.chars().count(), 500);
}

#[tokio::test]
async fn a_large_folder_is_read_in_batches() {
    let mails = (1..=450)
        .map(|n| mail(n * 2, "a@shop.example", "News", "x"))
        .collect();
    let server = Server::new(vec![inbox(mails)]);
    let reads = server.sync(&HashMap::new(), &SyncOptions::default()).await;
    assert_eq!(
        (
            reads[0].read,
            reads[0].checkpoint.as_ref().unwrap().last_uid
        ),
        (450, 900)
    );
    assert_eq!(
        server
            .log()
            .iter()
            .filter(|line| line.contains("HEADER.FIELDS"))
            .count(),
        3
    );
}

#[test]
fn a_checkpoint_survives_being_stored() {
    let checkpoint = Checkpoint {
        uid_validity: u32::MAX,
        last_uid: 42,
        since: "2026-12-11".parse().unwrap(),
        companies: Vec::new(),
    };
    let json = serde_json::to_string(&checkpoint).unwrap();
    assert_eq!(
        json,
        r#"{"uid_validity":4294967295,"last_uid":42,"since":"2026-12-11","companies":[]}"#
    );
    assert_eq!(
        serde_json::from_str::<Checkpoint>(&json).unwrap(),
        checkpoint
    );
    let by_folder = HashMap::from([("[Gmail]/All Mail".to_owned(), checkpoint)]);
    let json = serde_json::to_string(&by_folder).unwrap();
    assert_eq!(
        serde_json::from_str::<HashMap<String, Checkpoint>>(&json).unwrap(),
        by_folder
    );
}

#[test]
fn a_sync_can_run_on_any_thread() {
    fn send<T: Send>(_: T) {}
    let (account, known, options) = (account(), HashMap::new(), SyncOptions::default());
    send(sync(&account, PASSWORD, &known, &options));
    send(test_login(&account, PASSWORD));
}

/// Against a real server with real TLS. See `README.md` for how to start it.
///
/// Its certificate is signed by nobody, so this test accepts any.
#[tokio::test]
#[ignore = "needs GreenMail; see README.md"]
async fn greenmail_end_to_end() {
    let port = |name: &str, default: u16| {
        std::env::var(name).map_or(default, |port| port.parse().unwrap())
    };
    let account = Account {
        address: ME.to_owned(),
        host: "127.0.0.1".to_owned(),
        port: port("GREENMAIL_IMAPS", 3993),
    };
    let smtp = port("GREENMAIL_SMTP", 3025);

    send_mail(
        smtp,
        "jobs@maplewood.example",
        include_str!("../../tests/fixtures/interview.eml"),
    )
    .await;
    send_mail(
        smtp,
        "mum@family.example",
        "From: mum@family.example\r\nSubject: Dinner\r\n\r\nprivate\r\n",
    )
    .await;

    let tls = trusting_anything(&account).unwrap();
    let options = SyncOptions::default();

    // The library itself refuses this certificate.
    assert!(matches!(
        sync(&account, "secret", &HashMap::new(), &options).await,
        Err(MailError::Connect { .. })
    ));
    let wrong = test_login_over(&tls, &account, "wrong").await;
    assert!(matches!(wrong, Err(MailError::SignIn { .. })), "{wrong:?}");

    assert_eq!(
        test_login_over(&tls, &account, "secret").await.unwrap(),
        ["INBOX"]
    );
    let first = sync_over(
        &tls,
        &account,
        "secret",
        &HashMap::new(),
        &options,
        Timestamp::now(),
    )
    .await
    .unwrap();
    assert_eq!(
        (first.len(), first[0].read, first[0].error.as_deref()),
        (1, 2, None)
    );
    let [reply] = &first[0].replies[..] else {
        panic!("{first:?}")
    };
    assert_eq!(
        (reply.subject.as_str(), reply.signal),
        ("Interview f\u{fc}r die Stelle", Signal::Interview)
    );
    assert_eq!(reply.from_name, "J\u{f6}rg M\u{fc}ller");
    assert!(reply.snippet.starts_with("Dear Ana,"), "{}", reply.snippet);

    let again = sync_over(
        &tls,
        &account,
        "secret",
        &checkpoints(&first),
        &options,
        Timestamp::now(),
    )
    .await
    .unwrap();
    assert_eq!(
        (again[0].read, again[0].checkpoint.as_ref()),
        (0, first[0].checkpoint.as_ref())
    );
}

async fn send_mail(port: u16, from: &str, message: &str) {
    let mut smtp = BufReader::new(TcpStream::connect(("127.0.0.1", port)).await.unwrap());
    let message = message.replace("\r\n", "\n").replace('\n', "\r\n");
    let steps = [
        String::new(),
        "HELO localhost\r\n".to_owned(),
        format!("MAIL FROM:<{from}>\r\n"),
        format!("RCPT TO:<{ME}>\r\n"),
        "DATA\r\n".to_owned(),
        format!("{message}\r\n.\r\n"),
        "QUIT\r\n".to_owned(),
    ];
    for step in steps {
        smtp.write_all(step.as_bytes()).await.unwrap();
        let mut answer = String::new();
        smtp.read_line(&mut answer).await.unwrap();
        assert!(answer.starts_with(['2', '3']), "{step}: {answer}");
    }
    let _ = smtp.read_to_end(&mut Vec::new()).await;
}
