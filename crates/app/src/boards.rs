//! The job boards the user watches, and reading them.

use std::{sync::Arc, time::Duration};

use futures_util::{StreamExt, stream};
use jiff::Timestamp;
use jobhelm_core::{BoardOutcome, Job, Posting, Store, StoreError};
use jobhelm_sources::{CatalogEntry, SourceError};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    App, Kind, Problem,
    jobs::{said, why_not_readable},
    services::{BoardRules, Services},
    state::blocking,
};

/// Boards read at the same time.
const AT_ONCE: usize = 8;

/// A watched board, under its key.
const WATCHED: &str = "board:";
/// How the last read of a board went, under its key.
const LOG: &str = "board_read:";

/// How long to leave a board alone after a read that failed.
const RETRY_AFTER: Duration = Duration::from_mins(15);
/// The longest a service can ask JobHelm to stay away.
const LONGEST_WAIT: Duration = Duration::from_hours(24);
/// A feed only lists recent jobs. One that no read has listed for this long is
/// taken to be closed.
const FEED_JOB_LIFE: Duration = Duration::from_hours(30 * 24);

const PARTIAL: &str = "Jobs it no longer lists may still be shown.";

/// The feeds JobHelm can read, with the kind of work they list.
const FEEDS: [(&str, &str); 3] = [
    ("remotive", "Remote jobs"),
    ("jobicy", "Remote jobs"),
    ("arbeitnow", "Jobs in Germany, and remote jobs"),
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Watched {
    company: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Log {
    /// The last read that worked.
    read_at: Option<Timestamp>,
    /// The start of the last read, whether it worked or not.
    tried_at: Option<Timestamp>,
    /// When the user stopped watching it, which closed its jobs.
    removed_at: Option<Timestamp>,
    company: Option<String>,
    error: Option<String>,
    /// Something to ask the user about, which is not a failure.
    #[serde(default)]
    question: Option<String>,
    /// The service asked not to be read before this.
    #[serde(default)]
    wait_until: Option<Timestamp>,
    /// The last read found no such board.
    #[serde(default)]
    is_gone: bool,
}

impl Log {
    /// When the board may be read again, unless that is now. Each service says
    /// how often it may be asked.
    fn next_read(&self, rules: Option<&BoardRules>, now: Timestamp) -> Option<Timestamp> {
        // A time in the future means the clock was wrong then.
        let past = |at: Option<Timestamp>| at.filter(|at| *at <= now);
        let (read, tried) = (past(self.read_at), past(self.tried_at));
        let interval = rules.map_or(RETRY_AFTER, |rules| rules.min_interval);
        let after_read = read.and_then(|at| at.checked_add(interval).ok());
        let after_try = tried
            .filter(|tried| read.is_none_or(|read| *tried > read))
            .and_then(|at| at.checked_add(interval.min(RETRY_AFTER)).ok());
        // Further away than any service may ask for means the clock was wrong.
        let asked = self.wait_until.filter(|until| {
            now.checked_add(LONGEST_WAIT)
                .is_ok_and(|last| *until <= last)
        });
        after_read
            .max(after_try)
            .max(asked)
            .filter(|next| *next > now)
    }

    /// Keeps to what the service asked for when it refused, or forgets it.
    fn wait_for(&mut self, refusal: Option<&SourceError>, now: Timestamp) {
        self.wait_until = refusal
            .and_then(SourceError::retry_after)
            .and_then(|wait| now.checked_add(wait.min(LONGEST_WAIT)).ok());
    }
}

/// A watched board and how reading it goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct BoardStatus {
    /// Such as `greenhouse:acme`.
    pub key: String,
    /// The employer, or the board's own name when it lists many.
    pub company: String,
    /// The service it is on, such as `Greenhouse`.
    pub service: String,
    /// True for a feed of recent jobs from many employers.
    pub is_feed: bool,
    /// When jobs were last read from it.
    #[ts(type = "string | null")]
    pub last_read: Option<Timestamp>,
    /// When it may be read again, unless that is now: services ask for a pause
    /// between reads.
    #[ts(type = "string | null")]
    pub next_read: Option<Timestamp>,
    /// Jobs it lists now.
    pub open_jobs: u32,
    /// What went wrong the last time, if anything did.
    pub error: Option<String>,
    /// Something to check, such as whether the link is right. Not a failure.
    pub question: Option<String>,
}

/// An employer or a feed to follow with one click.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct StarterBoard {
    /// Its name.
    pub company: String,
    /// The board's key, to follow it with.
    pub board: String,
    /// The service it is on.
    pub service: String,
    /// Kinds of work it mostly hires for. Empty when not known.
    pub fields: Vec<String>,
    /// Countries it is known to hire in, as two letters. Empty when not known.
    pub countries: Vec<String>,
    /// True for a feed of recent jobs from many employers.
    pub is_feed: bool,
}

/// A board to watch.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct NewBoard {
    /// A link to the careers page, or a board's key.
    pub url: String,
    /// The employer's name, when the user gave one.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub company: Option<String>,
}

/// How far reading all boards has come.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct RefreshStatus {
    /// True while boards are being read.
    pub running: bool,
    /// Boards finished, failed ones included.
    pub done: u32,
    /// Boards to read.
    pub total: u32,
    /// Boards that answered with their jobs, or with some of them.
    pub read: u32,
    /// New jobs found so far.
    pub added: u32,
    /// Boards left alone, because they were read a short while ago.
    pub skipped: u32,
    /// Boards that could not be read completely.
    pub failures: Vec<BoardFailure>,
}

/// A board that could not be read completely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct BoardFailure {
    /// The board's key.
    pub key: String,
    /// Its name.
    pub company: String,
    /// What went wrong.
    pub error: String,
}

/// The watched boards, by name.
pub async fn list(app: &App) -> Result<Vec<BoardStatus>, Problem> {
    let services = Arc::clone(app.services());
    app.with_store(move |store| statuses(store, &*services))
        .await
}

/// Watches a board and reads it once, so that a mistake in the link shows at once.
/// Watching a board again changes its name when one is given, and does not read
/// it more often than its service allows.
pub async fn add(app: &App, board: NewBoard) -> Result<BoardStatus, Problem> {
    let link = board.url.trim();
    let key = app.services().board_key(link).ok_or_else(|| {
        let reason = why_not_readable(link);
        Problem::invalid(format!(
            "{reason} You can still keep a job from there: choose \"Add a job\" on the Jobs page \
             and paste its text."
        ))
    })?;
    let company = board
        .company
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty() && !is_feed(app, &key));
    let saved_key = key.clone();
    let (statuses_before, reopened) = app
        .with_store(move |store| {
            store.at_once(|store| {
                let setting = format!("{WATCHED}{saved_key}");
                let before: Option<Watched> = store.get(&setting)?;
                let company = company.or(before.clone().and_then(|before| before.company));
                store.put(&setting, &Watched { company })?;
                let mut reopened = Vec::new();
                // It may have been removed so recently that it cannot be read yet.
                let log_key = format!("{LOG}{saved_key}");
                if let Some(mut log) = store.get::<Log>(&log_key)?
                    && let Some(removed_at) = log.removed_at.take()
                {
                    reopened = store.reopen_board(&saved_key, removed_at)?;
                    store.put(&log_key, &log)?;
                }
                Ok((before, reopened))
            })
        })
        .await?;
    // A failed read is kept with the board and shown with it. Only a board that
    // is not there is not worth keeping.
    let was_new = statuses_before.is_none();
    let read = read_one(app.clone(), key.clone()).await?;
    if read.is_gone && was_new {
        forget(app, key, reopened).await?;
        return Err(Problem::new(
            Kind::NotFound,
            "This employer's job page is not there any more. It may have moved to another system. \
             Look for \"Careers\" on its own website, and paste that link here.",
        ));
    }
    list(app)
        .await?
        .into_iter()
        .find(|status| status.key == key)
        .ok_or_else(|| Problem::from(StoreError::NotFound("board")))
}

/// Takes back following a board that turned out not to be there. A job that the
/// user kept from it was open before, and stays open.
async fn forget(app: &App, key: String, reopened: Vec<i64>) -> Result<(), Problem> {
    app.with_store(move |store| {
        store.at_once(|store| {
            let now = Timestamp::now();
            store.close_jobs(&reopened, now)?;
            unfollow(store, &key, now)
        })
    })
    .await
}

/// Stops following a board, whose jobs were closed at `now`. What is kept about it
/// stops a board that is added again from being read too often.
fn unfollow(store: &mut Store, key: &str, now: Timestamp) -> Result<(), StoreError> {
    let log_key = format!("{LOG}{key}");
    let mut log: Log = store.get(&log_key)?.unwrap_or_default();
    log.removed_at = Some(now);
    store.put(&log_key, &log)?;
    store.remove(&format!("{WATCHED}{key}"))
}

pub(crate) async fn is_watched(app: &App, key: &str) -> Result<bool, Problem> {
    let setting = format!("{WATCHED}{key}");
    let watched = app
        .with_store(move |store| store.get::<Watched>(&setting))
        .await?;
    Ok(watched.is_some())
}

/// Employers to start with, and the feeds.
#[must_use]
pub fn starter_list(app: &App) -> Vec<StarterBoard> {
    let feeds = FEEDS.iter().filter_map(|(key, field)| {
        let rules = app.services().board_rules(key)?;
        Some(StarterBoard {
            company: rules.service.to_owned(),
            board: (*key).to_owned(),
            service: rules.service.to_owned(),
            fields: vec![(*field).to_owned()],
            countries: Vec::new(),
            is_feed: true,
        })
    });
    feeds
        .chain(jobhelm_sources::catalog().iter().map(starter))
        .collect()
}

/// Employers whose name fits, best first.
pub async fn search(query: String) -> Result<Vec<StarterBoard>, Problem> {
    const SHOWN: usize = 12;
    blocking(move || {
        let found = jobhelm_sources::search_directory(&query, SHOWN);
        found.iter().map(starter).collect()
    })
    .await
}

fn starter(entry: &CatalogEntry) -> StarterBoard {
    StarterBoard {
        company: entry.company.to_owned(),
        board: entry.board.key(),
        service: entry.board.service().to_owned(),
        fields: entry
            .fields
            .iter()
            .map(|field| (*field).to_owned())
            .collect(),
        countries: entry.countries.iter().map(ToString::to_string).collect(),
        is_feed: false,
    }
}

/// Stops watching a board. Its jobs count as closed; applications stay.
pub async fn remove(app: &App, key: String) -> Result<(), Problem> {
    app.with_store(move |store| {
        store.at_once(|store| {
            if store.get::<Watched>(&format!("{WATCHED}{key}"))?.is_none() {
                return Err(StoreError::NotFound("board"));
            }
            let now = Timestamp::now();
            store.close_board(&key, now)?;
            unfollow(store, &key, now)
        })
    })
    .await
}

/// Starts reading every board in the background. Does nothing when that is
/// already happening.
pub async fn start_refresh(app: &App) -> Result<(), Problem> {
    let boards = list(app).await?;
    if begin(app, boards.len()) {
        tokio::spawn(read_all(app.clone(), boards));
    }
    Ok(())
}

/// Reads every board, and returns how it went.
pub async fn refresh(app: &App) -> Result<RefreshStatus, Problem> {
    let boards = list(app).await?;
    if begin(app, boards.len()) {
        read_all(app.clone(), boards).await;
    }
    Ok(refresh_status(app))
}

/// How far reading the boards has come.
#[must_use]
pub fn refresh_status(app: &App) -> RefreshStatus {
    app.refresh_state().clone()
}

/// Claims the refresh. False when one is running.
fn begin(app: &App, boards: usize) -> bool {
    let mut state = app.refresh_state();
    if state.running {
        return false;
    }
    *state = RefreshStatus {
        running: true,
        total: u32::try_from(boards).unwrap_or(u32::MAX),
        ..RefreshStatus::default()
    };
    true
}

async fn read_all(app: App, boards: Vec<BoardStatus>) {
    stream::iter(boards)
        .for_each_concurrent(AT_ONCE, |board| {
            let app = app.clone();
            async move {
                // In a task of its own, a crash while reading one board is
                // reported and does not stop the others.
                let read = tokio::spawn(read_one(app.clone(), board.key.clone())).await;
                let error = match read {
                    Ok(Ok(read)) => {
                        let mut state = app.refresh_state();
                        state.added += read.outcome.added;
                        state.read += u32::from(read.has_answered);
                        state.skipped += u32::from(read.too_soon_until.is_some());
                        read.error
                    }
                    Ok(Err(problem)) => Some(problem.message),
                    Err(_) => Some("JobHelm stopped while reading this board.".into()),
                };
                let mut state = app.refresh_state();
                state.done += 1;
                state.failures.extend(error.map(|error| BoardFailure {
                    key: board.key,
                    company: board.company,
                    error,
                }));
            }
        })
        .await;
    app.refresh_state().running = false;
}

/// What one read changed, and what was wrong with it.
#[derive(Debug, Default)]
pub(crate) struct Read {
    outcome: BoardOutcome,
    /// It listed its jobs, or some of them.
    has_answered: bool,
    /// When it may be read, if it was left alone because that is not now.
    pub(crate) too_soon_until: Option<Timestamp>,
    /// There is no such board.
    is_gone: bool,
    /// What went wrong with the board, if anything did.
    pub(crate) error: Option<String>,
}

/// Reads a board to find one job, whether the user watches it or not. What it
/// lists is stored, so look for the job there afterwards.
pub(crate) async fn read_for_job(app: &App, key: String) -> Result<Read, Problem> {
    read_board(app, key).await
}

/// True when a job is stored closed because nobody watches its board. Whether the
/// employer still has it is then known only from the board.
pub(crate) async fn is_set_aside(app: &App, job: &Job) -> Result<bool, Problem> {
    let source = &job.posting.source;
    let is_closed = job.closed_at.is_some() && app.services().board_rules(source).is_some();
    Ok(is_closed && !is_watched(app, source).await?)
}

/// True for a service with the jobs of many employers.
pub(crate) fn is_feed(app: &App, key: &str) -> bool {
    let rules = app.services().board_rules(key);
    rules.is_some_and(|rules| rules.is_feed)
}

/// Says whether the employer still lists a job that [`is_set_aside`], from a new
/// read of the board or, when that is not allowed yet, from the last one. The
/// inner error says why that is not known.
pub(crate) async fn is_still_listed(app: &App, job: &Job) -> Result<Result<bool, String>, Problem> {
    let (id, key) = (job.id, job.posting.source.clone());
    let is_feed = is_feed(app, &key);
    read_board(app, key.clone()).await?;
    app.with_store(move |store| {
        let log: Log = store.get(&format!("{LOG}{key}"))?.unwrap_or_default();
        if log.is_gone {
            return Ok(Ok(false));
        }
        match (log.read_at, log.removed_at) {
            (Some(read_at), Some(removed_at)) if log.tried_at.is_none_or(|at| at <= read_at) => {
                let listed = store.was_listed(id, read_at, removed_at)?;
                // A read that was not complete proves only what it listed.
                let gap = log.error.or(log.question).or(is_feed.then(|| {
                    "This service lists only its newest jobs, and this one is not among them."
                        .to_owned()
                }));
                Ok(match gap {
                    Some(reason) if !listed => Err(reason),
                    _ => Ok(listed),
                })
            }
            _ => Ok(Err(log.error.unwrap_or_else(|| {
                "JobHelm could not ask this employer about the job.".to_owned()
            }))),
        }
    })
    .await
}

/// Says whether a board's service asked JobHelm to stay away for now.
pub(crate) async fn is_waiting(app: &App, key: &str) -> Result<bool, Problem> {
    let setting = format!("{LOG}{key}");
    let log = app
        .with_store(move |store| store.get::<Log>(&setting))
        .await?;
    let until = log.and_then(|log| log.wait_until);
    Ok(until.is_some_and(|until| until > Timestamp::now()))
}

/// Keeps a wait that a service asked for while it was read for one job.
pub(crate) async fn keep_wait(app: &App, key: &str, error: &SourceError) -> Result<(), Problem> {
    if error.retry_after().is_none() {
        return Ok(());
    }
    let (setting, error) = (format!("{LOG}{key}"), error.clone());
    app.with_store(move |store| {
        store.at_once(|store| {
            let mut log: Log = store.get(&setting)?.unwrap_or_default();
            log.wait_for(Some(&error), Timestamp::now());
            store.put(&setting, &log)
        })
    })
    .await
}

/// Reads a board that the user watches.
async fn read_one(app: App, key: String) -> Result<Read, Problem> {
    let setting = format!("{WATCHED}{key}");
    let watched = app
        .with_store(move |store| store.get::<Watched>(&setting))
        .await?;
    if watched.is_none() {
        return Ok(Read::default());
    }
    read_board(&app, key).await
}

/// Reads a board, unless it is too soon, and stores what it lists. Only a
/// problem with the store is an error here; a problem with the board is part of
/// the result.
async fn read_board(app: &App, key: String) -> Result<Read, Problem> {
    let rules = app.services().board_rules(&key);
    let claimed = {
        let key = key.clone();
        app.with_store(move |store| store.at_once(|store| claim(store, &key, rules.as_ref())))
            .await?
    };
    let company = match claimed {
        Claim::Read { company } => company,
        Claim::Leave(read) => return Ok(read),
    };
    let board = app.services().read_board(&key, company.as_deref()).await;
    let mut postings = Vec::new();
    let board = board.map(|mut board| {
        postings = std::mem::take(&mut board.postings);
        board
    });
    let company = single_company(&postings);
    let is_feed = rules.is_some_and(|rules| rules.is_feed);
    app.with_store(move |store| {
        store.at_once(|store| {
            let is_watched = store.get::<Watched>(&format!("{WATCHED}{key}"))?.is_some();
            let now = Timestamp::now();
            let log_key = format!("{LOG}{key}");
            let mut log: Log = store.get(&log_key)?.unwrap_or_default();
            log.is_gone = matches!(board, Err(SourceError::NotFound { .. }));
            let refusal = board
                .as_ref()
                .map_or_else(Some, |board| board.problem.as_ref());
            log.wait_for(refusal, now);
            let has_answered = board.is_ok();
            let outcome = match board {
                Ok(board) => {
                    // A feed is never complete, and that is no failure.
                    let complete = board.complete && !is_feed && board.problem.is_none();
                    let outcome = if is_watched {
                        store.record_board(&key, &postings, complete, now)?
                    } else {
                        // It was read for one job, or removed in the meantime. Its jobs
                        // are kept as those of a removed board are.
                        let before = log.removed_at.replace(now);
                        store.record_unwatched(&key, &postings, complete, before, now)?
                    };
                    log.read_at = Some(now);
                    log.company = company.or(log.company);
                    (log.error, log.question) = match &board.problem {
                        None => (None, None),
                        Some(problem @ SourceError::NoJobsListed { .. }) => {
                            (None, Some(said(problem)))
                        }
                        Some(problem) if is_feed => (Some(said(problem)), None),
                        Some(problem) => (Some(format!("{} {PARTIAL}", said(problem))), None),
                    };
                    outcome
                }
                Err(error) => {
                    log.error = Some(said(&error));
                    log.question = None;
                    BoardOutcome::default()
                }
            };
            if is_feed && let Ok(since) = now.checked_sub(FEED_JOB_LIFE) {
                store.close_unlisted(&key, since, now)?;
            }
            store.put(&log_key, &log)?;
            Ok(Read {
                outcome,
                has_answered,
                too_soon_until: None,
                is_gone: log.is_gone,
                error: log.error,
            })
        })
    })
    .await
}

enum Claim {
    /// It is this caller's turn to read the board.
    Read { company: Option<String> },
    /// There is nothing to do now.
    Leave(Read),
}

/// Notes that a read starts. Writing that down before the read means that a
/// second click, or a second copy of JobHelm, leaves the board alone.
fn claim(store: &mut Store, key: &str, rules: Option<&BoardRules>) -> Result<Claim, StoreError> {
    let watched: Watched = store.get(&format!("{WATCHED}{key}"))?.unwrap_or_default();
    let now = Timestamp::now();
    let log_key = format!("{LOG}{key}");
    let mut log: Log = store.get(&log_key)?.unwrap_or_default();
    let next_read = log.next_read(rules, now);
    if next_read.is_some() {
        return Ok(Claim::Leave(Read {
            too_soon_until: next_read,
            is_gone: log.is_gone,
            error: log.error,
            ..Read::default()
        }));
    }
    log.tried_at = Some(now);
    store.put(&log_key, &log)?;
    Ok(Claim::Read {
        company: watched.company,
    })
}

/// The employer, when all postings have the same one.
fn single_company(postings: &[Posting]) -> Option<String> {
    let (first, rest) = postings.split_first()?;
    rest.iter()
        .all(|posting| posting.company == first.company)
        .then(|| first.company.clone())
}

fn statuses(store: &Store, services: &dyn Services) -> Result<Vec<BoardStatus>, StoreError> {
    let now = Timestamp::now();
    let open_jobs = store.open_jobs()?;
    let mut boards = Vec::new();
    for (key, watched) in store.list::<Watched>(WATCHED)? {
        let log: Log = store.get(&format!("{LOG}{key}"))?.unwrap_or_default();
        let rules = services.board_rules(&key);
        let (kind, name) = key.split_once(':').unwrap_or((&key, &key));
        let service = rules.map_or(kind, |rules| rules.service);
        let is_feed = rules.is_some_and(|rules| rules.is_feed);
        boards.push(BoardStatus {
            company: watched
                .company
                .or(log.company.clone().filter(|_| !is_feed))
                .unwrap_or_else(|| if is_feed { service } else { name }.to_owned()),
            service: service.to_owned(),
            is_feed,
            last_read: log.read_at,
            next_read: log.next_read(rules.as_ref(), now),
            open_jobs: open_jobs.get(&key).copied().unwrap_or(0),
            error: log.error,
            question: log.question,
            key,
        });
    }
    boards.sort_by_cached_key(|board| (board.company.to_lowercase(), board.key.clone()));
    Ok(boards)
}

/// Fails when what is stored about boards is not what this module writes.
pub(crate) fn check_settings(store: &Store) -> Result<(), StoreError> {
    store.list::<Watched>(WATCHED)?;
    store.list::<Log>(LOG)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_is_left_alone_for_as_long_as_its_service_asks() {
        let at = |minute: i64| Timestamp::from_second(1_000_000 + minute * 60).unwrap();
        let rules = BoardRules {
            service: "Remotive",
            is_feed: true,
            min_interval: Duration::from_hours(6),
        };
        let next = |read: Option<i64>, tried: Option<i64>, now: i64| {
            let log = Log {
                read_at: read.map(at),
                tried_at: tried.map(at),
                ..Log::default()
            };
            log.next_read(Some(&rules), at(now))
        };
        assert_eq!(next(None, None, 0), None, "never read");
        assert_eq!(next(Some(1), Some(0), 2), Some(at(361)), "just read");
        assert_eq!(next(Some(1), Some(0), 361), None, "long enough ago");
        assert_eq!(next(None, Some(0), 1), Some(at(15)), "failed or running");
        assert_eq!(next(None, Some(0), 15), None, "another try");
        assert_eq!(next(Some(0), Some(359), 359), Some(at(374)), "failed later");
        assert_eq!(next(Some(0), Some(5), 6), Some(at(360)), "the longer one");
        assert_eq!(next(Some(99), Some(98), 2), None, "the clock was wrong");
    }
}
