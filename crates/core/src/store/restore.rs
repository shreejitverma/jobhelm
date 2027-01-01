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
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{BUSY_TIMEOUT, MIGRATIONS, Result, Store, StoreError, migrate, sql::At};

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
    /// The copy of what it held before.
    pub previous: PathBuf,
}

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
    /// Checks that a file is a backup that [`Store::restore`] can use, and says
    /// what is in it. Changes nothing.
    pub fn inspect_backup(file: &Path, scratch: &Path) -> Result<BackupSummary> {
        let copy = usable_copy(file, scratch)?;
        summarize(&copy.connection)
    }

    /// Replaces everything with what a backup holds. The current data is first
    /// kept as a dated copy in `folder`, which must be on the same computer's
    /// disk and hold enough space.
    pub fn restore(&mut self, file: &Path, folder: &Path, now: Timestamp) -> Result<Restored> {
        self.restore_step_by_step(file, folder, now, &mut |_| {})
    }

    fn restore_step_by_step(
        &mut self,
        file: &Path,
        folder: &Path,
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
        let copy = usable_copy(file, folder)?;
        reached(Moment::Checked);
        let summary = summarize(&copy.connection)?;
        reached(Moment::CopyReady);

        let previous = self.keep_previous(folder, now)?;
        reached(Moment::PreviousKept);

        self.write_all_from(&copy.connection, reached)?;
        reached(Moment::Written);
        sound(&self.connection)?;
        Ok(Restored { summary, previous })
    }

    /// Copies the current data to a new file that says when.
    fn keep_previous(&self, folder: &Path, now: Timestamp) -> Result<PathBuf> {
        let when = now
            .to_zoned_datetime(TimeZone::system())
            .strftime("%Y-%m-%d-%H%M%S")
            .to_string();
        for number in 1..100 {
            let more = if number == 1 {
                String::new()
            } else {
                format!("-{number}")
            };
            let to = folder.join(format!("jobhelm-before-restore-{when}{more}.db"));
            match self.backup(&to) {
                Err(StoreError::Conflict(_)) => {}
                done => {
                    done?;
                    sync_folder(folder)?;
                    return Ok(to);
                }
            }
        }
        Err(StoreError::Conflict(
            "JobHelm could not find a free name for the copy of your current data.".into(),
        ))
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

/// A checked copy of a backup, brought up to date. The file goes away with it.
struct UsableCopy {
    connection: Connection,
    // Dropped after the connection, which Windows needs.
    _file: TemporaryFile,
}

struct TemporaryFile(PathBuf);

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        // What is left behind is only a copy, and the next restore replaces it.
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
    let damaged = |_| {
        StoreError::Invalid(
            "This backup is damaged, so JobHelm did not use it. Try an older one. Nothing was \
             changed."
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
    // Nothing in a file from elsewhere may run while it is looked at.
    source.pragma_update(None, "trusted_schema", false)?;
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
    let mut expected = Connection::open_in_memory()?;
    migrate(&mut expected, &MIGRATIONS[..version])?;
    if version == 0 || schema(&source)? != schema(&expected)? {
        return Err(not_ours());
    }
    sound(&source).map_err(damaged)?;

    let path = folder.join(format!(".jobhelm-restoring-{}.db", std::process::id()));
    let temporary = TemporaryFile(path);
    let _ = fs::remove_file(&temporary.0);
    let mut copy = private_database(&temporary.0)?;
    Backup::new(&source, &mut copy)?.run_to_completion(
        PAGES_AT_ONCE,
        Duration::from_millis(50),
        None,
    )?;
    migrate(&mut copy, MIGRATIONS)?;
    sound(&copy).map_err(damaged)?;
    Ok(UsableCopy {
        connection: copy,
        _file: temporary,
    })
}

/// A new database that only this user of the computer can read.
fn private_database(path: &Path) -> Result<Connection> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?;
    let connection = Connection::open(path)?;
    connection.pragma_update(None, "trusted_schema", false)?;
    connection.pragma_update(None, "foreign_keys", true)?;
    Ok(connection)
}

/// Everything a database is made of, apart from what SQLite adds itself. Two
/// databases that went through the same steps have the same.
fn schema(connection: &Connection) -> Result<Vec<(String, String, String)>> {
    Ok(connection
        .prepare(
            "SELECT type, name, coalesce(sql, '') FROM sqlite_schema
             WHERE name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY type, name",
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

        let summary = Store::inspect_backup(&backup, folder.path()).unwrap();
        assert_eq!((summary.applications, summary.jobs), (1, 2000));
        assert_eq!(summary.last_change, Some(moment(0)));
        assert_eq!(companies(&store), ["Now"], "looking changes nothing");

        let done = store.restore(&backup, folder.path(), moment(5)).unwrap();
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
        store.restore(&backup, folder.path(), moment(5)).unwrap();
        store.restore(&backup, folder.path(), moment(5)).unwrap();
        assert_eq!(copies(folder.path()).len(), 2);
    }

    #[test]
    fn a_backup_from_every_older_version_can_be_restored() {
        let (folder, live, _) = setting();
        for version in 1..=MIGRATIONS.len() {
            let old = folder.path().join(format!("old-{version}.db"));
            let mut connection = Connection::open(&old).unwrap();
            migrate(&mut connection, &MIGRATIONS[..version]).unwrap();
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
            store.restore(&old, folder.path(), moment(0)).unwrap();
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
            let refused = store.restore(&file(name), folder.path(), moment(0));
            assert!(refused.is_err(), "{name}");
            assert_eq!(companies(&store), ["Now"], "{name}");
        }
        assert!(matches!(
            store.restore(&file("newer.db"), folder.path(), moment(0)),
            Err(StoreError::TooNew)
        ));
        assert!(
            store
                .restore(folder.path(), folder.path(), moment(0))
                .is_err()
        );
        assert_eq!(copies(folder.path()), Vec::<PathBuf>::new());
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
        let refused = store.restore(&backup, folder.path(), moment(0));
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
                .restore(&folder.path().join("then.db"), folder.path(), moment(9))
                .unwrap();
            assert_eq!(companies(&store), ["Then"]);
        }
    }
}
