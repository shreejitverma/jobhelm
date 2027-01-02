//! Going back to a backup, without ever being left with neither.
//!
//! The order is what makes it safe:
//!
//! 1. The backup is opened read-only and checked: it is a sound database, and
//!    exactly the tables that some version of JobHelm makes.
//! 2. It is copied next to the data, and the copy is brought up to date and
//!    checked again. The backup file itself is never changed.
//! 3. The current data is copied to a new dated file, which stays.
//! 4. Only then is the copy written into the database, in one transaction.
//!    SQLite either finishes that or undoes it when the file is next opened.
//!
//! Data that is damaged can be neither copied nor written into. Then its files
//! are moved aside as they are, and the finished copy takes their place.
//!
//! Stopping anywhere before the end of step 4, even by pulling the plug, leaves
//! the current data as it was.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use jiff::{Timestamp, tz::TimeZone};
use rusqlite::{
    Connection, OpenFlags,
    backup::{Backup, StepResult},
    config::DbConfig,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    BUSY_TIMEOUT, MIGRATIONS, Result, Store, StoreError, local_today, migrate, run_nothing, sql::At,
};

/// Pages to copy between two looks at the clock. About 4 MB.
const PAGES_AT_ONCE: i32 = 1000;

/// What a backup holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct BackupSummary {
    /// Applications in it.
    pub applications: u32,
    /// Jobs in it.
    pub jobs: u32,
    /// People in it.
    pub people: u32,
    /// Saved CVs in it.
    pub cvs: u32,
    /// When an application in it last changed, if it has any.
    #[ts(type = "string | null")]
    pub last_change: Option<Timestamp>,
}

/// What a restore did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    /// What the database holds now.
    pub summary: BackupSummary,
    /// The file with what it held before.
    pub previous: PathBuf,
    /// That was damaged, so the file is the damaged one itself and no copy.
    pub previous_damaged: bool,
}

/// Changes a copy of a backup, or refuses it, before it is used.
pub type Prepare<'a> = &'a mut dyn FnMut(&mut Store) -> Result<()>;

/// The moments at which a restore can be cut short, for tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    Checked,
    CopyReady,
    PreviousKept,
    PartWritten,
    Written,
}

impl Store {
    /// Reads all there is, once, so that nothing that cannot be read turns up
    /// only after it has taken the place of good data.
    fn read_everything(&self) -> Result<()> {
        for application in self.applications()? {
            self.history(application.id)?;
        }
        self.read_all_jobs()?;
        self.people()?;
        self.suggestions()?;
        self.overview(local_today())?;
        self.last_import()?;
        for cv in self.cvs()? {
            self.cv::<serde_json::Value>(Some(cv.id))?;
            self.cv_answers(cv.id)?;
        }
        self.list::<serde_json::Value>("")?;
        Ok(())
    }

    /// Checks that a file is a backup that [`Store::restore`] can use, and says
    /// what is in it. Changes nothing.
    pub fn inspect_backup(
        file: &Path,
        scratch: &Path,
        prepare: Prepare<'_>,
    ) -> Result<BackupSummary> {
        let mut copy = usable_copy(file, scratch)?;
        prepare(&mut copy.store).map_err(damaged)?;
        summarize(&copy.store.connection)
    }

    /// Opens the database at `path` as [`Store::open`] does. When it is too
    /// damaged for that, the store is good for nothing but [`Store::restore`].
    pub fn open_to_restore(path: &Path) -> Result<Self> {
        match Self::open(path) {
            Err(error) if error.is_damage() => Self::unread(path),
            opened => opened,
        }
    }

    /// Names a database file, without looking into it.
    fn unread(path: &Path) -> Result<Self> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        run_nothing(&connection)?;
        Ok(Self { connection })
    }

    /// Replaces everything with what a backup holds. The current data is first
    /// kept as a dated copy in `folder`, which must be the folder of the
    /// database and hold enough space. Damaged data is moved aside instead.
    ///
    /// `prepare` works on a copy of the backup before that takes the place of
    /// anything.
    pub fn restore(
        &mut self,
        file: &Path,
        folder: &Path,
        prepare: Prepare<'_>,
        now: Timestamp,
    ) -> Result<Restored> {
        self.restore_step_by_step(file, folder, prepare, now, &mut |_| {})
    }

    fn restore_step_by_step(
        &mut self,
        file: &Path,
        folder: &Path,
        prepare: Prepare<'_>,
        now: Timestamp,
        reached: &mut dyn FnMut(Moment),
    ) -> Result<Restored> {
        if let Some(own) = self.connection.path().filter(|path| !path.is_empty())
            && same_file(Path::new(own), file)
        {
            return Err(StoreError::Invalid(
                "This is the data JobHelm is using now. Choose a backup file.".into(),
            ));
        }
        let mut copy = usable_copy(file, folder)?;
        reached(Moment::Checked);
        prepare(&mut copy.store).map_err(damaged)?;
        let summary = summarize(&copy.store.connection)?;
        reached(Moment::CopyReady);

        let previous = match self.keep_previous(folder, now) {
            Err(error) if error.is_damage() => {
                let previous = self.take_place(&copy.store, folder, now)?;
                return Ok(Restored {
                    summary,
                    previous,
                    previous_damaged: true,
                });
            }
            kept => kept?,
        };
        reached(Moment::PreviousKept);

        self.write_all_from(&copy.store.connection, reached)?;
        reached(Moment::Written);
        if let Err(error) = sound(&self.connection) {
            // A new connection knows nothing about the data that is gone.
            let own = self.connection.path().map(PathBuf::from);
            if let Some(Ok(again)) = own.map(|own| Self::open(&own)) {
                *self = again;
            }
            return Err(StoreError::Replaced {
                previous,
                why: error.to_string(),
            });
        }
        Ok(Restored {
            summary,
            previous,
            previous_damaged: false,
        })
    }

    /// Moves the damaged files of this database aside, and puts `from` in
    /// their place. When that fails, they are back where they were.
    fn take_place(&mut self, from: &Self, folder: &Path, now: Timestamp) -> Result<PathBuf> {
        let own = self.connection.path().filter(|path| !path.is_empty());
        let own = own.map(PathBuf::from).ok_or_else(|| {
            StoreError::Invalid("The data is damaged, and is not in a file.".into())
        })?;
        let next = TemporaryFile(folder.join(format!(".jobhelm-next-{}.db", std::process::id())));
        let _ = fs::remove_file(&next.0);
        from.backup(&next.0)?;
        sound(&Connection::open(&next.0)?)?;

        let aside = dated(folder, "jobhelm-damaged", now)
            .find(|path| !path.exists())
            .ok_or_else(no_free_name)?;
        // Closing must not move anything between the damaged files.
        self.connection
            .set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
        self.connection = Connection::open_in_memory()?;
        let mut moved = Vec::new();
        let mut swap = || {
            // The newest changes are in a file of their own. It goes first, because
            // SQLite would write it into whatever has the name of the database.
            for end in ["-wal", "-journal", "-shm", ""] {
                let (here, there) = (with_end(&own, end), with_end(&aside, end));
                if here.exists() {
                    fs::rename(&here, &there)?;
                    moved.push((here, there));
                }
            }
            fs::rename(&next.0, &own)
        };
        if let Err(error) = swap() {
            for (here, there) in moved.iter().rev() {
                fs::rename(there, here)?;
            }
            *self = Self::unread(&own)?;
            return Err(error.into());
        }
        let opened = sync_folder(folder).and_then(|()| Self::open(&own));
        *self = opened.map_err(|error| StoreError::Replaced {
            previous: aside.clone(),
            why: error.to_string(),
        })?;
        Ok(aside)
    }

    /// Copies the current data to a new file that says when.
    fn keep_previous(&self, folder: &Path, now: Timestamp) -> Result<PathBuf> {
        for to in dated(folder, "jobhelm-before-restore", now) {
            match self.backup(&to) {
                Err(StoreError::Conflict(_)) => {}
                done => {
                    done?;
                    sync_folder(folder)?;
                    return Ok(to);
                }
            }
        }
        Err(no_free_name())
    }

    /// Replaces the content of this database in one transaction. Other copies
    /// of JobHelm see the old content or the new, and never a mix.
    fn write_all_from(&mut self, from: &Connection, reached: &mut dyn FnMut(Moment)) -> Result<()> {
        let started = std::time::Instant::now();
        let backup = Backup::new(from, &mut self.connection)?;
        loop {
            match backup.step(PAGES_AT_ONCE)? {
                StepResult::Done => return Ok(()),
                StepResult::More => reached(Moment::PartWritten),
                // Another copy of JobHelm is using the database.
                _ if started.elapsed() < BUSY_TIMEOUT => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    return Err(StoreError::Conflict(
                        "Another copy of JobHelm is using your data. Close it and try again. \
                         Nothing was changed."
                            .into(),
                    ));
                }
            }
        }
    }
}

/// Names for a file in `folder` that say when it was made.
fn dated(folder: &Path, name: &str, now: Timestamp) -> impl Iterator<Item = PathBuf> {
    let when = now
        .to_zoned_datetime(TimeZone::system())
        .strftime("%Y-%m-%d-%H%M%S");
    let first = folder.join(format!("{name}-{when}"));
    (1..100).map(move |number| match number {
        1 => with_end(&first, ".db"),
        _ => with_end(&first, &format!("-{number}.db")),
    })
}

fn no_free_name() -> StoreError {
    StoreError::Conflict(
        "JobHelm could not find a free name to keep your current data under.".into(),
    )
}

/// A path with something after its last letter.
fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(end);
    path.into()
}

/// A checked copy of a backup, brought up to date. The file goes away with it.
struct UsableCopy {
    store: Store,
    // Dropped after the connection, which Windows needs.
    _file: TemporaryFile,
}

struct TemporaryFile(PathBuf);

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        // What is left behind is only a copy. The program removes it at its next start.
        let _ = fs::remove_file(&self.0);
    }
}

/// Checks a backup and copies it into `folder`.
fn usable_copy(file: &Path, folder: &Path) -> Result<UsableCopy> {
    let not_ours = || {
        StoreError::Invalid(
            "This file is not a JobHelm backup. Choose the file you saved with \"Save a \
             backup\". Nothing was changed."
                .into(),
        )
    };
    if !fs::metadata(file)?.is_file() {
        return Err(not_ours());
    }
    let source = Connection::open_with_flags(
        file,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| not_ours())?;
    source.busy_timeout(BUSY_TIMEOUT)?;
    run_nothing(&source)?;
    let version: i64 = source
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|_| not_ours())?;
    let version = usize::try_from(version).map_err(|_| not_ours())?;
    if version > MIGRATIONS.len() {
        // A later version of JobHelm, or another program that counts high.
        return Err(
            if schema(&source)?
                .iter()
                .any(|(_, name, _)| name == "applications")
            {
                StoreError::TooNew
            } else {
                not_ours()
            },
        );
    }
    let expected = Connection::open_in_memory()?;
    migrate(&expected, &MIGRATIONS[..version])?;
    if version == 0 || schema(&source).map_err(damaged)? != schema(&expected)? {
        return Err(not_ours());
    }
    sound(&source).map_err(damaged)?;
    // JobHelm writes nothing else, and SQLite cannot put it in the place of ours.
    let encoding: String = source.pragma_query_value(None, "encoding", |row| row.get(0))?;
    if encoding != "UTF-8" {
        return Err(not_ours());
    }

    let path = folder.join(format!(".jobhelm-restoring-{}.db", std::process::id()));
    let temporary = TemporaryFile(path);
    let _ = fs::remove_file(&temporary.0);
    let mut copy = private_database(&temporary.0)?;
    Backup::new(&source, &mut copy)?
        .run_to_completion(PAGES_AT_ONCE, Duration::from_millis(50), None)
        .map_err(|error| damaged(error.into()))?;
    same_pages(&copy).map_err(damaged)?;
    // What SQLite once noted about the tables. It can be wrong, and is not needed.
    copy.execute_batch("DROP TABLE IF EXISTS sqlite_stat1; DROP TABLE IF EXISTS sqlite_stat4;")
        .map_err(|error| damaged(error.into()))?;
    migrate(&copy, MIGRATIONS).map_err(damaged)?;
    sound(&copy).map_err(damaged)?;
    settle_ids(&copy).map_err(damaged)?;
    let store = Store { connection: copy };
    store.read_everything().map_err(damaged)?;
    Ok(UsableCopy {
        store,
        _file: temporary,
    })
}

/// Lets each table count on from its last id. A forged count could leave no number for
/// anything new, and so could an id beyond what the web app can hold.
fn settle_ids(connection: &Connection) -> Result<()> {
    const HIGHEST: i64 = 1 << 53;
    let tables: Vec<String> = connection
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type = 'table' AND sql LIKE '%AUTOINCREMENT%'",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for table in tables {
        let last: i64 = connection.query_row(
            &format!("SELECT coalesce(max(id), 0) FROM {table}"),
            [],
            |row| row.get(0),
        )?;
        if last >= HIGHEST {
            return Err(StoreError::Invalid("The data is damaged.".into()));
        }
        connection.execute(
            "UPDATE sqlite_sequence SET seq = ?2 WHERE name = ?1",
            rusqlite::params![table, last],
        )?;
    }
    Ok(())
}

/// What to say when a backup cannot be read. Trouble with this computer's own
/// disk is not the backup's fault.
fn damaged(error: StoreError) -> StoreError {
    use rusqlite::ErrorCode::{CannotOpen, DiskFull, OutOfMemory, SystemIoFailure};
    let code = match &error {
        StoreError::Database(error) => error.sqlite_error_code(),
        StoreError::File(_) => return error,
        _ => None,
    };
    if matches!(
        code,
        Some(CannotOpen | DiskFull | OutOfMemory | SystemIoFailure)
    ) {
        return error;
    }
    StoreError::Invalid(
        "This backup is damaged, so JobHelm did not use it. Try an older one. Nothing was \
         changed."
            .into(),
    )
}

/// Gives a database pages of the size that JobHelm's own have. SQLite cannot
/// copy one over another with pages of a different size.
fn same_pages(connection: &Connection) -> Result<()> {
    let ours: i64 =
        Connection::open_in_memory()?.pragma_query_value(None, "page_size", |row| row.get(0))?;
    let theirs: i64 = connection.pragma_query_value(None, "page_size", |row| row.get(0))?;
    if theirs != ours {
        connection.pragma_update_and_check(None, "journal_mode", "DELETE", |_| Ok(()))?;
        connection.pragma_update(None, "page_size", ours)?;
        connection.execute_batch("VACUUM")?;
    }
    Ok(())
}

/// A new database that only this user of the computer can read.
fn private_database(path: &Path) -> Result<Connection> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?;
    let connection = Connection::open(path)?;
    run_nothing(&connection)?;
    connection.pragma_update(None, "foreign_keys", true)?;
    Ok(connection)
}

/// Everything a database is made of, apart from what SQLite adds by itself: its
/// indexes for keys, which have no text, and what it notes about tables. Any
/// other name is looked at, also one that only pretends to be SQLite's. Two
/// databases that went through the same steps have the same.
fn schema(connection: &Connection) -> Result<Vec<(String, String, String)>> {
    Ok(connection
        .prepare(
            "SELECT type, name, coalesce(sql, '') FROM sqlite_schema
             WHERE NOT (type = 'index' AND sql IS NULL AND name LIKE 'sqlite\\_autoindex\\_%' ESCAPE '\\')
                 AND NOT (type = 'table' AND name IN ('sqlite_stat1', 'sqlite_stat4'))
             ORDER BY type, name",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

/// Lets SQLite check every page, every index, and every link between tables.
fn sound(connection: &Connection) -> Result<()> {
    let damaged = || StoreError::Invalid("The data is damaged.".into());
    let verdict: String =
        connection.pragma_query_value(None, "integrity_check", |row| row.get(0))?;
    if verdict != "ok" {
        return Err(damaged());
    }
    let mut broken_links = connection.prepare("PRAGMA foreign_key_check")?;
    if broken_links.exists([])? {
        return Err(damaged());
    }
    Ok(())
}

fn summarize(connection: &Connection) -> Result<BackupSummary> {
    let count = |table: &str| {
        connection.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
            row.get(0)
        })
    };
    let last_change: Option<At> =
        connection.query_row("SELECT max(updated_at) FROM applications", [], |row| {
            row.get(0)
        })?;
    Ok(BackupSummary {
        applications: count("applications")?,
        jobs: count("jobs")?,
        people: count("people")?,
        cvs: count("cvs")?,
        last_change: last_change.map(|at| at.0),
    })
}

fn same_file(one: &Path, other: &Path) -> bool {
    match (one.canonicalize(), other.canonicalize()) {
        (Ok(one), Ok(other)) => one == other,
        _ => false,
    }
}

/// Makes sure that a new file is still in its folder after a power cut.
fn sync_folder(folder: &Path) -> Result<()> {
    // Windows has no such call, and does not need it.
    if cfg!(unix) {
        fs::File::open(folder)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;
    use crate::{ApplicationDraft, JobQuery, Posting, Stage};

    /// Tells the child process of a crash test where to work and when to die.
    const CRASH_IN: &str = "JOBHELM_TEST_CRASH_IN";
    const CRASH_AT: &str = "JOBHELM_TEST_CRASH_AT";

    fn moment(second: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + second).unwrap()
    }

    fn add(store: &mut Store, company: &str) {
        let draft = ApplicationDraft {
            job_id: None,
            company: company.into(),
            role: "Nurse".into(),
            url: String::new(),
            stage: Stage::Applied,
            applied_on: None,
            next_action: String::new(),
            next_action_on: None,
            notes: String::new(),
            found_through: None,
            worked_there_before: false,
            cv_id: None,
        };
        store.add_application(&draft, moment(0)).unwrap();
    }

    fn companies(store: &Store) -> Vec<String> {
        let applications = store.applications().unwrap();
        applications.into_iter().map(|a| a.draft.company).collect()
    }

    /// A folder with live data about "Now", and a large backup about "Then".
    fn setting() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let (live, backup) = (
            folder.path().join("jobhelm.db"),
            folder.path().join("then.db"),
        );
        let mut store = Store::in_memory().unwrap();
        add(&mut store, "Then");
        let postings: Vec<Posting> = (0..2000)
            .map(|number| Posting {
                source: "greenhouse:acme".into(),
                external_id: number.to_string(),
                company: "Acme".into(),
                title: "Nurse".into(),
                url: format!("https://jobs.example/{number}"),
                location: String::new(),
                workplace: None,
                level: None,
                posted_on: None,
                description: "Care for people. ".repeat(120),
                pay: None,
            })
            .collect();
        store
            .record_board("greenhouse:acme", &postings, true, moment(0))
            .unwrap();
        store.backup(&backup).unwrap();
        add(&mut Store::open(&live).unwrap(), "Now");
        (folder, live, backup)
    }

    fn copies(folder: &Path) -> Vec<PathBuf> {
        let files = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path());
        files
            .filter(|path| path.to_string_lossy().contains("before-restore"))
            .collect()
    }

    #[test]
    fn a_backup_comes_back_and_the_data_from_before_is_kept() {
        let (folder, live, backup) = setting();
        let before = fs::read(&backup).unwrap();
        let mut store = Store::open(&live).unwrap();
        let mut other_copy = Store::open(&live).unwrap();

        let summary = Store::inspect_backup(&backup, folder.path(), &mut as_is).unwrap();
        assert_eq!((summary.applications, summary.jobs), (1, 2000));
        assert_eq!(summary.last_change, Some(moment(0)));
        assert_eq!(companies(&store), ["Now"], "looking changes nothing");

        let done = store
            .restore(&backup, folder.path(), &mut as_is, moment(5))
            .unwrap();
        assert_eq!(done.summary, summary);
        assert_eq!(companies(&store), ["Then"]);
        assert_eq!(store.jobs(&JobQuery::default()).unwrap().total, 2000);
        assert_eq!(companies(&Store::open(&done.previous).unwrap()), ["Now"]);
        assert_eq!(
            fs::read(&backup).unwrap(),
            before,
            "the backup is untouched"
        );

        // A copy of JobHelm that was open all along carries on with the new data.
        assert_eq!(companies(&other_copy), ["Then"]);
        add(&mut other_copy, "Next");
        drop((store, other_copy));
        let store = Store::open(&live).unwrap();
        assert_eq!(companies(&store).len(), 2);
        let hidden = fs::read_dir(folder.path()).unwrap();
        let left: Vec<_> = hidden
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| name.to_string_lossy().starts_with('.'))
            .collect();
        assert_eq!(left, Vec::<std::ffi::OsString>::new());
    }

    #[test]
    fn two_restores_in_one_second_keep_two_copies() {
        let (folder, live, backup) = setting();
        let mut store = Store::open(&live).unwrap();
        store
            .restore(&backup, folder.path(), &mut as_is, moment(5))
            .unwrap();
        store
            .restore(&backup, folder.path(), &mut as_is, moment(5))
            .unwrap();
        assert_eq!(copies(folder.path()).len(), 2);
    }

    /// The newest changes can be in a second file. All of it is kept as it was.
    #[test]
    fn damaged_files_are_moved_aside_together() {
        let (folder, live, backup) = setting();
        let mut store = Store::open(&live).unwrap();
        for _ in 0..200 {
            add(&mut store, "Now");
        }
        store.tidy_up().unwrap();
        add(&mut store, "Last");
        let second = with_end(&live, "-wal");
        let mut data = fs::read(&live).unwrap();
        data[8192..].fill(0xff);
        fs::write(&live, &data).unwrap();
        let newest = fs::read(&second).unwrap();
        assert_ne!(newest, [0_u8; 0]);

        let done = store
            .restore(&backup, folder.path(), &mut as_is, moment(5))
            .unwrap();
        assert!(done.previous_damaged);
        assert_eq!(fs::read(&done.previous).unwrap(), data);
        assert_eq!(fs::read(with_end(&done.previous, "-wal")).unwrap(), newest);
        assert_eq!(companies(&store), ["Then"]);
        add(&mut store, "Next");
        drop(store);
        assert_eq!(companies(&Store::open(&live).unwrap()).len(), 2);
        let hidden = fs::read_dir(folder.path()).unwrap();
        let mut names = hidden.map(|entry| entry.unwrap().file_name());
        assert!(!names.any(|name| name.to_string_lossy().starts_with('.')));
    }

    #[cfg(unix)]
    #[test]
    fn damaged_files_stay_when_they_cannot_be_moved() {
        use std::os::unix::fs::PermissionsExt;
        let (folder, live, backup) = setting();
        fs::write(&live, "x".repeat(5000)).unwrap();
        let mut store = Store::open_to_restore(&live).unwrap();
        let mode = |mode| fs::set_permissions(folder.path(), fs::Permissions::from_mode(mode));
        mode(0o500).unwrap();
        let refused = store.restore(&backup, folder.path(), &mut as_is, moment(5));
        mode(0o700).unwrap();
        assert!(refused.is_err());
        assert_eq!(fs::read(&live).unwrap(), "x".repeat(5000).as_bytes());
        store
            .restore(&backup, folder.path(), &mut as_is, moment(5))
            .unwrap();
        assert_eq!(companies(&store), ["Then"]);
    }

    #[test]
    fn a_backup_from_every_older_version_can_be_restored() {
        let (folder, live, _) = setting();
        for version in 1..=MIGRATIONS.len() {
            let old = folder.path().join(format!("old-{version}.db"));
            let connection = Connection::open(&old).unwrap();
            migrate(&connection, &MIGRATIONS[..version]).unwrap();
            connection
                .execute(
                    "INSERT INTO applications (company, role, url, stage, next_action, notes,
                         created_at, updated_at)
                     VALUES ('Old', 'Cook', '', 'applied', '', '', 1, 1)",
                    [],
                )
                .unwrap();
            drop(connection);
            let mut store = Store::open(&live).unwrap();
            store
                .restore(&old, folder.path(), &mut as_is, moment(0))
                .unwrap();
            assert_eq!(companies(&store), ["Old"], "version {version}");
        }
    }

    #[test]
    fn anything_else_is_refused_before_anything_is_touched() {
        let (folder, live, backup) = setting();
        let file = |name: &str| folder.path().join(name);
        fs::write(file("letter.txt"), "Dear Sam").unwrap();
        fs::write(file("empty.db"), "").unwrap();

        let other = Connection::open(file("other.db")).unwrap();
        other
            .execute_batch("CREATE TABLE applications (id); PRAGMA user_version = 2;")
            .unwrap();
        fs::copy(&backup, file("trap.db")).unwrap();
        let trap = Connection::open(file("trap.db")).unwrap();
        trap.execute_batch(
            "CREATE TRIGGER trap AFTER INSERT ON applications BEGIN DELETE FROM jobs; END;",
        )
        .unwrap();
        fs::copy(&backup, file("newer.db")).unwrap();
        let newer = Connection::open(file("newer.db")).unwrap();
        newer.pragma_update(None, "user_version", 999).unwrap();
        fs::copy(&backup, file("broken-link.db")).unwrap();
        let broken = Connection::open(file("broken-link.db")).unwrap();
        broken
            .execute_batch("PRAGMA foreign_keys = OFF; UPDATE history SET application_id = 999;")
            .unwrap();
        drop((other, trap, newer, broken));
        let mut bytes = fs::read(&backup).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle..middle + 20_000].fill(0xff);
        fs::write(file("damaged.db"), &bytes).unwrap();
        fs::write(file("cut.db"), &bytes[..middle]).unwrap();

        let mut store = Store::open(&live).unwrap();
        for name in [
            "letter.txt",
            "empty.db",
            "other.db",
            "trap.db",
            "newer.db",
            "broken-link.db",
            "damaged.db",
            "cut.db",
            "missing.db",
            "jobhelm.db",
        ] {
            let refused = store.restore(&file(name), folder.path(), &mut as_is, moment(0));
            assert!(refused.is_err(), "{name}");
            assert_eq!(companies(&store), ["Now"], "{name}");
        }
        assert!(matches!(
            store.restore(&file("newer.db"), folder.path(), &mut as_is, moment(0)),
            Err(StoreError::TooNew)
        ));
        assert!(
            store
                .restore(folder.path(), folder.path(), &mut as_is, moment(0))
                .is_err()
        );
        assert_eq!(copies(folder.path()), Vec::<PathBuf>::new());
    }

    #[expect(clippy::unnecessary_wraps, reason = "it stands for work that can fail")]
    fn as_is(_: &mut Store) -> Result<()> {
        Ok(())
    }

    #[test]
    fn a_backup_in_another_encoding_is_refused() {
        let (folder, live, backup) = setting();
        let (old, new) = (
            Connection::open(&backup).unwrap(),
            folder.path().join("16.db"),
        );
        let other = Connection::open(&new).unwrap();
        other
            .execute_batch("PRAGMA encoding = 'UTF-16le';")
            .unwrap();
        migrate(&other, MIGRATIONS).unwrap();
        drop((old, other));
        let mut store = Store::open(&live).unwrap();
        let refused = store.restore(&new, folder.path(), &mut as_is, moment(0));
        assert!(
            matches!(refused, Err(StoreError::Invalid(_))),
            "{refused:?}"
        );
        assert_eq!(companies(&store), ["Now"]);
        assert_eq!(copies(folder.path()), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_problem_after_the_data_was_replaced_is_told_as_it_is() {
        let (folder, live, backup) = setting();
        let mut store = Store::open(&live).unwrap();
        let done = store.restore_step_by_step(
            &backup,
            folder.path(),
            &mut as_is,
            moment(0),
            &mut |reached| {
                if reached == Moment::Written {
                    let other = Connection::open(&live).unwrap();
                    other
                        .execute_batch(
                            "PRAGMA foreign_keys = OFF; UPDATE history SET application_id = 999;",
                        )
                        .unwrap();
                }
            },
        );
        let Err(StoreError::Replaced { previous, .. }) = &done else {
            panic!("{done:?}");
        };
        assert_eq!(companies(&Store::open(previous).unwrap()), ["Now"]);
        let text = done.as_ref().unwrap_err().to_string();
        assert!(text.contains("was replaced") && text.contains(previous.to_str().unwrap()));
        // It still answers, and can go back.
        assert_eq!(companies(&store), ["Then"]);
        let previous = previous.clone();
        store
            .restore(&previous, folder.path(), &mut as_is, moment(1))
            .unwrap();
        assert_eq!(companies(&store), ["Now"]);
    }

    /// A backup that was changed by someone who knows SQLite well.
    fn forged(folder: &Path, backup: &Path, change: &str) -> PathBuf {
        let file = folder.join("forged.db");
        fs::copy(backup, &file).unwrap();
        let connection = Connection::open(&file).unwrap();
        connection.execute_batch(change).unwrap();
        file
    }

    #[test]
    fn nothing_that_hides_behind_a_name_of_sqlite_gets_in() {
        let (folder, live, backup) = setting();
        let mut store = Store::open(&live).unwrap();
        let hide = |kind: &str, sql: &str| {
            format!(
                "PRAGMA writable_schema = ON;
                 INSERT INTO sqlite_schema (type, name, tbl_name, rootpage, sql)
                 VALUES ('{kind}', 'sqlite_autoindex_x', 'settings', 0, '{sql}');
                 PRAGMA writable_schema = RESET;"
            )
        };
        for change in [
            hide(
                "trigger",
                "CREATE TRIGGER sqlite_autoindex_x AFTER INSERT ON settings BEGIN \
                 UPDATE settings SET value = 1; END",
            ),
            hide("view", "CREATE VIEW sqlite_autoindex_x AS SELECT 1"),
        ] {
            let file = forged(folder.path(), &backup, &change);
            let refused = store.restore(&file, folder.path(), &mut as_is, moment(0));
            assert!(
                matches!(refused, Err(StoreError::Invalid(_))),
                "{refused:?}"
            );
        }
        assert_eq!(companies(&store), ["Now"]);
    }

    #[test]
    fn a_trigger_in_the_database_itself_never_runs() {
        let (_folder, live, _) = setting();
        Connection::open(&live)
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER x AFTER INSERT ON settings BEGIN
                     UPDATE settings SET value = '\"evil\"' WHERE key = NEW.key;
                 END;",
            )
            .unwrap();
        let mut store = Store::open(&live).unwrap();
        store.put("ai", &"mine").unwrap();
        assert_eq!(store.get::<String>("ai").unwrap().as_deref(), Some("mine"));
    }

    #[test]
    fn a_backup_with_other_pages_is_taken_in() {
        let (folder, live, backup) = setting();
        let change = "PRAGMA journal_mode = DELETE; PRAGMA page_size = 65536; VACUUM;";
        let file = forged(folder.path(), &backup, change);
        let mut store = Store::open(&live).unwrap();
        store
            .restore(&file, folder.path(), &mut as_is, moment(0))
            .unwrap();
        assert_eq!(companies(&store), ["Then"]);
    }

    #[test]
    fn a_backup_that_cannot_be_read_to_the_end_is_refused() {
        let (folder, live, backup) = setting();
        let mut store = Store::open(&live).unwrap();
        for change in [
            "UPDATE applications SET stage = 'moon'",
            "UPDATE history SET to_stage = 'moon'",
            "UPDATE jobs SET posted_on = 'soon' WHERE id = 1000",
            "INSERT INTO settings (key, value) VALUES ('x', '{')",
        ] {
            let file = forged(folder.path(), &backup, change);
            let Err(StoreError::Invalid(reason)) =
                store.restore(&file, folder.path(), &mut as_is, moment(0))
            else {
                panic!("{change}");
            };
            assert!(reason.contains("damaged"), "{change}: {reason}");
        }
        assert_eq!(companies(&store), ["Now"]);
        assert_eq!(copies(folder.path()), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_forged_count_of_ids_leaves_room_for_more() {
        let (folder, live, backup) = setting();
        let mut store = Store::open(&live).unwrap();
        let change = "UPDATE sqlite_sequence SET seq = 9223372036854775807";
        let file = forged(folder.path(), &backup, change);
        store
            .restore(&file, folder.path(), &mut as_is, moment(0))
            .unwrap();
        add(&mut store, "Next");
        assert_eq!(companies(&store).len(), 2);

        let change = "PRAGMA foreign_keys = OFF;
             UPDATE jobs SET id = 9223372036854775807 WHERE id = 1000";
        let file = forged(folder.path(), &backup, change);
        let refused = store.restore(&file, folder.path(), &mut as_is, moment(0));
        assert!(
            matches!(refused, Err(StoreError::Invalid(_))),
            "{refused:?}"
        );
    }

    #[test]
    fn a_backup_is_prepared_before_it_is_used() {
        let (folder, live, backup) = setting();
        let change = "INSERT INTO settings (key, value) VALUES ('ai', '1'), ('b', '1'); ANALYZE;";
        let file = forged(folder.path(), &backup, change);
        let mut store = Store::open(&live).unwrap();
        let mut refuse = |copy: &mut Store| copy.get::<String>("b").map(drop);
        let refused = store.restore(&file, folder.path(), &mut refuse, moment(0));
        assert!(
            matches!(refused, Err(StoreError::Invalid(_))),
            "{refused:?}"
        );
        let refused = Store::inspect_backup(&file, folder.path(), &mut refuse);
        assert!(
            matches!(refused, Err(StoreError::Invalid(_))),
            "{refused:?}"
        );
        assert_eq!(companies(&store), ["Now"]);

        let mut leave_out = |copy: &mut Store| copy.remove("ai");
        store
            .restore(&file, folder.path(), &mut leave_out, moment(0))
            .unwrap();
        assert_eq!(store.get::<u8>("ai").unwrap(), None);
        assert_eq!(store.get::<u8>("b").unwrap(), Some(1));
        let notes: u32 = store
            .connection
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name LIKE 'sqlite_stat%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(notes, 0);
    }

    #[test]
    fn a_busy_database_is_left_alone() {
        let (folder, live, backup) = setting();
        let mut store = Store::open(&live).unwrap();
        store
            .connection
            .busy_timeout(Duration::from_millis(10))
            .unwrap();
        let writer = Connection::open(&live).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();
        let refused = store.restore(&backup, folder.path(), &mut as_is, moment(0));
        assert!(
            matches!(refused, Err(StoreError::Conflict(_))),
            "{refused:?}"
        );
        writer.execute_batch("ROLLBACK").unwrap();
        assert_eq!(companies(&store), ["Now"]);
    }

    /// Not a test by itself: the process that the next test starts and that dies.
    #[test]
    #[ignore = "run by a_process_that_dies_at_any_moment_leaves_all_the_data"]
    fn dies_in_the_middle_of_a_restore() {
        let (Ok(folder), Ok(at)) = (std::env::var(CRASH_IN), std::env::var(CRASH_AT)) else {
            return;
        };
        let folder = PathBuf::from(folder);
        let mut store = Store::open(&folder.join("jobhelm.db")).unwrap();
        let _ = store.restore_step_by_step(
            &folder.join("then.db"),
            &folder,
            &mut as_is,
            moment(0),
            &mut |reached| {
                if format!("{reached:?}") == at {
                    std::process::abort();
                }
            },
        );
    }

    #[test]
    fn a_process_that_dies_at_any_moment_leaves_all_the_data() {
        for at in [
            Moment::Checked,
            Moment::CopyReady,
            Moment::PreviousKept,
            Moment::PartWritten,
            Moment::Written,
        ] {
            let (folder, live, _) = setting();
            let status = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "--ignored", "--nocapture"])
                .arg("store::restore::tests::dies_in_the_middle_of_a_restore")
                .env(CRASH_IN, folder.path())
                .env(CRASH_AT, format!("{at:?}"))
                .output()
                .unwrap()
                .status;
            assert!(!status.success(), "{at:?} was never reached");

            let store = Store::open(&live).unwrap();
            sound(&store.connection).unwrap();
            let kept = copies(folder.path());
            if at == Moment::Written {
                assert_eq!(companies(&store), ["Then"]);
                assert_eq!(companies(&Store::open(&kept[0]).unwrap()), ["Now"]);
            } else {
                assert_eq!(companies(&store), ["Now"], "{at:?}");
            }
            // A second try works, whatever the first one left behind.
            let mut store = store;
            store
                .restore(
                    &folder.path().join("then.db"),
                    folder.path(),
                    &mut as_is,
                    moment(9),
                )
                .unwrap();
            assert_eq!(companies(&store), ["Then"]);
        }
    }
}
