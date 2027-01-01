//! Backups: making one, looking into one, and going back to one.

use std::{
    io,
    path::{Path, PathBuf},
};

use axum::body::{Body, Bytes};
use futures_util::{Stream, StreamExt, stream};
use jiff::{Timestamp, ZonedDateTime};
use jobhelm_core::{BackupSummary, Store};
use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
};
use ts_rs::TS;

use crate::{App, Kind, Problem, assistant, mail, state::blocking};

/// The settings that say where a password, a key, or a CV is sent.
const CONNECTIONS: &[&str] = &[assistant::AI, mail::ACCOUNT, mail::CHECKPOINTS, mail::LOG];

/// The largest backup to take in: far more than a job search fills.
const MAX_BACKUP: u64 = 4 * 1024 * 1024 * 1024;

/// What restoring a backup did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct RestoreDone {
    /// What JobHelm holds now.
    pub now: BackupSummary,
    /// The file with everything from before.
    pub previous: String,
    /// The AI connection was not taken over, and has to be made again. A backup
    /// must not decide where a saved key or a CV goes.
    pub reconnect_ai: bool,
    /// Mail accounts to connect again, for the same reason.
    pub reconnect_mail: Vec<String>,
}

/// A backup on its way to the browser. The file goes away when it is sent.
pub struct Download {
    /// A name for it, with today's date.
    pub name: String,
    /// Its content.
    pub body: Body,
}

fn no_room(error: &io::Error) -> Problem {
    Problem::new(
        Kind::Internal,
        format!("JobHelm could not write a file in its data folder ({error})."),
    )
}

/// Makes a backup to download.
pub async fn download(app: &App) -> Result<Download, Problem> {
    let scratch = scratch(app).await?;
    let path = scratch.path().join("backup.db");
    let to = path.clone();
    app.with_store(move |store| store.backup(&to)).await?;
    let file = File::open(&path).await.map_err(|error| no_room(&error))?;
    let parts = stream::try_unfold((file, scratch), |(mut file, scratch)| async move {
        let mut part = vec![0; 64 * 1024];
        let size = file.read(&mut part).await?;
        part.truncate(size);
        Ok::<_, io::Error>((size > 0).then(|| (Bytes::from(part), (file, scratch))))
    });
    Ok(Download {
        name: format!("jobhelm-backup-{}.db", ZonedDateTime::now().date()),
        body: Body::from_stream(parts),
    })
}

/// Says what is in a backup, and changes nothing.
pub async fn inspect<E>(
    app: &App,
    upload: impl Stream<Item = Result<Bytes, E>> + Unpin,
) -> Result<BackupSummary, Problem> {
    let (scratch, file) = receive(app, upload).await?;
    let summary = blocking(move || Store::inspect_backup(&file, scratch.path())).await?;
    Ok(summary?)
}

/// Goes back to a backup that the browser sends.
pub async fn restore<E>(
    app: &App,
    upload: impl Stream<Item = Result<Bytes, E>> + Unpin,
) -> Result<RestoreDone, Problem> {
    let _restoring = app.start_restoring();
    let (scratch, file) = receive(app, upload).await?;
    let done = restore_file(app, file).await;
    drop(scratch);
    done
}

/// Goes back to a backup. Checking mail waits, so that nothing it read before
/// is written after.
pub async fn restore_file(app: &App, file: PathBuf) -> Result<RestoreDone, Problem> {
    let _restoring = app.start_restoring();
    let _turn = app.mail_turn().lock().await;
    let _ai_turn = app.ai_turn().lock().await;
    let folder = app.folder().to_owned();
    let _in_use = use_scratch(&folder).map_err(|error| no_room(&error))?;
    let (key, passwords) = app
        .with_store(|store| {
            Ok((
                assistant::saved_key_name(store)?,
                mail::saved_passwords(store)?,
            ))
        })
        .await?;
    let done = app
        .with_store(move |store| store.restore(&file, &folder, CONNECTIONS, Timestamp::now()))
        .await?;
    let left_out = |prefix: &str| {
        let names = done.left_out.iter();
        names
            .filter_map(|name| name.strip_prefix(prefix))
            .map(str::to_owned)
            .collect()
    };
    let mut reconnect_mail: Vec<String> = left_out(mail::ACCOUNT);
    reconnect_mail.extend(passwords.keys().cloned());
    reconnect_mail.sort();
    reconnect_mail.dedup();
    let connected_ai: Vec<String> = left_out(assistant::AI);
    let reconnect_ai = key.is_some() || !connected_ai.is_empty();
    // What is saved now belongs to connections that are gone. An entry that
    // cannot be removed can still only go to the place in its name.
    let _ = app
        .with_secrets(move |secrets| {
            let names = passwords.into_values().chain(key);
            names
                .map(|name| secrets.delete(&name))
                .fold(Ok(()), Result::and)
        })
        .await;
    Ok(RestoreDone {
        now: done.summary,
        previous: done.previous.display().to_string(),
        reconnect_ai,
        reconnect_mail,
    })
}

/// Writes an upload to a file in the data folder, where there is room for it
/// and nobody else can read it.
async fn receive<E>(
    app: &App,
    mut upload: impl Stream<Item = Result<Bytes, E>> + Unpin,
) -> Result<(Scratch, PathBuf), Problem> {
    let scratch = scratch(app).await?;
    let path = scratch.path().join("upload.db");
    let mut file = File::create(&path).await.map_err(|error| no_room(&error))?;
    let mut size = 0;
    while let Some(part) = upload.next().await {
        let part = part.map_err(|_| {
            Problem::invalid("The file did not arrive completely. Choose it again.")
        })?;
        size += part.len() as u64;
        if size > MAX_BACKUP {
            return Err(Problem::new(
                Kind::TooLarge,
                "This file is too large to be a JobHelm backup.",
            ));
        }
        file.write_all(&part)
            .await
            .map_err(|error| no_room(&error))?;
    }
    file.flush().await.map_err(|error| no_room(&error))?;
    Ok((scratch, path))
}

/// A folder for passing files through. It goes away with its contents.
struct Scratch {
    folder: TempDir,
    _in_use: std::fs::File,
}

impl Scratch {
    fn path(&self) -> &Path {
        self.folder.path()
    }
}

async fn scratch(app: &App) -> Result<Scratch, Problem> {
    let folder = app.folder().to_owned();
    let made = blocking(move || {
        Ok(Scratch {
            _in_use: use_scratch(&folder)?,
            folder: tempfile::Builder::new()
                .prefix(SCRATCH)
                .tempdir_in(folder)?,
        })
    });
    made.await?.map_err(|error| no_room(&error))
}

/// What the names of passing files and folders start with, also in the store.
const SCRATCH: &str = ".jobhelm-";

/// Says that there are passing files in a data folder, for as long as the
/// answer lives. Every copy of JobHelm sees that.
fn use_scratch(folder: &Path) -> io::Result<std::fs::File> {
    let lock = open_lock(folder)?;
    lock.lock_shared()?;
    Ok(lock)
}

fn open_lock(folder: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true).append(true).create(true);
    options.open(folder.join("jobhelm.lock"))
}

/// Removes passing files that a crash left behind. They are whole copies of the
/// user's data. Nothing is removed while any copy of JobHelm uses such files.
pub(crate) fn clean_up(folder: &Path) {
    // All of this is tidying: when it fails, the next start tries again.
    let Ok(lock) = open_lock(folder) else {
        return;
    };
    if lock.try_lock().is_err() {
        return;
    }
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if !entry.file_name().to_string_lossy().starts_with(SCRATCH) {
            continue;
        }
        let path = entry.path();
        let _ = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
    }
}
