//! Backups: making one, looking into one, and going back to one.

use std::{io, path::PathBuf};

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

use crate::{App, Kind, Problem, state::blocking};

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
    let (scratch, file) = receive(app, upload).await?;
    let done = restore_file(app, file).await;
    drop(scratch);
    done
}

/// Goes back to a backup. Checking mail waits, so that nothing it read before
/// is written after.
pub async fn restore_file(app: &App, file: PathBuf) -> Result<RestoreDone, Problem> {
    let _turn = app.mail_turn().lock().await;
    let folder = app.folder().to_owned();
    let done = app
        .with_store(move |store| store.restore(&file, &folder, Timestamp::now()))
        .await?;
    Ok(RestoreDone {
        now: done.summary,
        previous: done.previous.display().to_string(),
    })
}

/// Writes an upload to a file in the data folder, where there is room for it
/// and nobody else can read it.
async fn receive<E>(
    app: &App,
    mut upload: impl Stream<Item = Result<Bytes, E>> + Unpin,
) -> Result<(TempDir, PathBuf), Problem> {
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
async fn scratch(app: &App) -> Result<TempDir, Problem> {
    let folder = app.folder().to_owned();
    let made = blocking(move || {
        tempfile::Builder::new()
            .prefix(".jobhelm-")
            .tempdir_in(folder)
    });
    made.await?.map_err(|error| no_room(&error))
}
