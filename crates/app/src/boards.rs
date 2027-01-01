//! The job boards the user watches, and reading them.

use futures_util::{StreamExt, stream};
use jiff::Timestamp;
use jobhelm_core::{BoardOutcome, Store, StoreError};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{App, Problem};

/// Boards read at the same time.
const AT_ONCE: usize = 8;

/// A watched board, under its key.
const WATCHED: &str = "board:";
/// How the last read of a board went, under its key.
const LOG: &str = "board_read:";

const PARTIAL: &str =
    "Only part of this board could be read. Jobs it no longer lists may still be shown.";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Watched {
    company: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Log {
    read_at: Option<Timestamp>,
    company: Option<String>,
    error: Option<String>,
}

/// A watched board and how reading it goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct BoardStatus {
    /// Such as `greenhouse:acme`.
    pub key: String,
    /// The employer, or the board's own name when it lists many.
    pub company: String,
    /// When jobs were last read from it.
    #[ts(type = "string | null")]
    pub last_read: Option<Timestamp>,
    /// Jobs it lists now.
    pub open_jobs: u32,
    /// What went wrong the last time, if anything did.
    pub error: Option<String>,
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
    /// New jobs found so far.
    pub added: u32,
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
    app.with_store(|store| statuses(store)).await
}

/// Watches a board and reads it once, so that a mistake in the link shows at once.
/// Watching a board again changes its name when one is given.
pub async fn add(app: &App, board: NewBoard) -> Result<BoardStatus, Problem> {
    let key = app.services().board_key(board.url.trim()).ok_or_else(|| {
        Problem::invalid(
            "JobHelm cannot read jobs from that link. Paste the link to the employer's page that \
             lists its jobs.",
        )
    })?;
    let company = board
        .company
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    let saved_key = key.clone();
    app.with_store(move |store| {
        let setting = format!("{WATCHED}{saved_key}");
        let before: Watched = store.get(&setting)?.unwrap_or_default();
        let company = company.or(before.company);
        store.put(&setting, &Watched { company })
    })
    .await?;
    // A failed read is kept with the board and shown with it.
    read_one(app.clone(), key.clone()).await?;
    list(app)
        .await?
        .into_iter()
        .find(|status| status.key == key)
        .ok_or_else(|| Problem::from(StoreError::NotFound("board")))
}

/// Stops watching a board. Its jobs count as closed; applications stay.
pub async fn remove(app: &App, key: String) -> Result<(), Problem> {
    app.with_store(move |store| {
        let setting = format!("{WATCHED}{key}");
        if store.get::<Watched>(&setting)?.is_none() {
            return Err(StoreError::NotFound("board"));
        }
        store.record_board(&key, &[], true, Timestamp::now())?;
        store.remove(&format!("{LOG}{key}"))?;
        store.remove(&setting)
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
                        app.refresh_state().added += read.outcome.added;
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
struct Read {
    outcome: BoardOutcome,
    error: Option<String>,
}

/// Reads a board and stores what it lists. Only a problem with the store is an
/// error here; a problem with the board is part of the result.
async fn read_one(app: App, key: String) -> Result<Read, Problem> {
    let setting = format!("{WATCHED}{key}");
    let Some(watched) = app
        .with_store(move |store| store.get::<Watched>(&setting))
        .await?
    else {
        return Ok(Read::default());
    };
    let board = app
        .services()
        .read_board(&key, watched.company.as_deref())
        .await;
    app.with_store(move |store| {
        // The user may have removed it in the meantime.
        if store.get::<Watched>(&format!("{WATCHED}{key}"))?.is_none() {
            return Ok(Read::default());
        }
        let log_key = format!("{LOG}{key}");
        let mut log: Log = store.get(&log_key)?.unwrap_or_default();
        let outcome = match board {
            Ok(board) => {
                let now = Timestamp::now();
                let outcome = store.record_board(&key, &board.postings, board.complete, now)?;
                log = Log {
                    read_at: Some(now),
                    company: single_company(&board.postings).or(log.company),
                    error: (!board.complete).then(|| PARTIAL.to_owned()),
                };
                outcome
            }
            Err(error) => {
                log.error = Some(error.0);
                BoardOutcome::default()
            }
        };
        store.put(&log_key, &log)?;
        Ok(Read {
            outcome,
            error: log.error,
        })
    })
    .await
}

/// The employer, when all postings have the same one.
fn single_company(postings: &[jobhelm_core::Posting]) -> Option<String> {
    let (first, rest) = postings.split_first()?;
    rest.iter()
        .all(|posting| posting.company == first.company)
        .then(|| first.company.clone())
}

fn statuses(store: &Store) -> Result<Vec<BoardStatus>, StoreError> {
    let open_jobs = store.open_jobs()?;
    let mut boards = Vec::new();
    for (key, watched) in store.list::<Watched>(WATCHED)? {
        let log: Log = store.get(&format!("{LOG}{key}"))?.unwrap_or_default();
        let name = key.split_once(':').map_or(key.as_str(), |(_, name)| name);
        boards.push(BoardStatus {
            company: watched
                .company
                .or(log.company)
                .unwrap_or_else(|| name.to_owned()),
            last_read: log.read_at,
            open_jobs: open_jobs.get(&key).copied().unwrap_or(0),
            error: log.error,
            key,
        });
    }
    boards.sort_by_cached_key(|board| (board.company.to_lowercase(), board.key.clone()));
    Ok(boards)
}
