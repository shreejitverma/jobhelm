//! Everything JobHelm remembers, in one SQLite file.

mod applications;
mod cvs;
mod imports;
mod jobs;
mod overview;
mod people;
mod replies;
mod restore;
mod sql;
mod write;

use std::{
    fs,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    path::{Path, PathBuf},
    time::Duration,
};

use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, config::DbConfig, params};
use serde::{Serialize, de::DeserializeOwned};

pub use cvs::{CvAnswer, CvInfo};
pub use imports::{Duplicate, ImportDone, ImportRecord, ImportUndone, Imported};
pub use jobs::{BoardOutcome, JobQuery, Locations, Page, Whereabouts};
pub use overview::{
    Overview, Rates, SourceCount, SourceInsight, SourceVerdict, StageCount, StaleApplication,
    WeekCount,
};
pub use people::{FollowUp, Person, PersonDraft, PersonLink};
pub use replies::Decision;
pub use restore::{BackupSummary, Restored};
use write::{Ends, Write};

/// What can go wrong in the store. Each message can be shown to the user.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    /// SQLite reported a problem.
    #[error("JobHelm could not read or save its data ({0}).")]
    Database(#[from] rusqlite::Error),
    /// A file could not be used.
    #[error("JobHelm could not use that file ({0}).")]
    File(#[from] std::io::Error),
    /// A saved setting is not what this version expects.
    #[error("JobHelm could not read or save the setting \"{key}\" ({source}).")]
    Setting {
        /// The setting.
        key: String,
        /// What was wrong with it.
        source: serde_json::Error,
    },
    /// The file belongs to a later version, which this one could damage.
    #[error(
        "This data was saved by a newer version of JobHelm. Update JobHelm, then open it again."
    )]
    TooNew,
    /// A backup took the place of the data, and then something went wrong.
    #[error(
        "Your data was replaced with the backup, but JobHelm then found a problem with it ({why}). \
         Everything from before is in {}. Close JobHelm and open it again. If that does not help, \
         restore another backup.",
        previous.display()
    )]
    Replaced {
        /// The file with what the database held before.
        previous: PathBuf,
        /// What went wrong.
        why: String,
    },
    /// There is nothing with that id.
    #[error("That {0} is not here any more. Reload the page to see what is.")]
    NotFound(&'static str),
    /// The request makes no sense as given.
    #[error("{0}")]
    Invalid(String),
    /// The request does not fit with what is already stored.
    #[error("{0}")]
    Conflict(String),
}

impl StoreError {
    /// True when the database file itself is damaged, and cannot be read or copied.
    #[must_use]
    pub fn is_damage(&self) -> bool {
        use rusqlite::ErrorCode::{ConstraintViolation, DatabaseCorrupt, NotADatabase};
        let code = match self {
            Self::Database(error) => error.sqlite_error_code(),
            _ => None,
        };
        // A copy of damaged rows can break the rules of its own tables.
        matches!(
            code,
            Some(DatabaseCorrupt | NotADatabase | ConstraintViolation)
        )
    }
}

/// Shorthand for results from the store.
pub(crate) type Result<T> = std::result::Result<T, StoreError>;

/// Each step takes the database from one version to the next. Never edit a step
/// that has been released; add another.
const MIGRATIONS: &[&str] = &[
    include_str!("schema.sql"),
    include_str!("last_listed.sql"),
    include_str!("pay.sql"),
    include_str!("people.sql"),
    include_str!("lasting_job_ids.sql"),
    include_str!("lasting_application_ids.sql"),
];

/// How long to wait while another JobHelm is writing.
const BUSY_TIMEOUT: Duration = Duration::from_secs(10);

/// The local database.
#[derive(Debug)]
pub struct Store {
    connection: Connection,
}

impl Store {
    /// Opens the database at `path`, creating it or bringing it up to date.
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    /// An empty database that is gone when dropped.
    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(connection: Connection) -> Result<Self> {
        connection.busy_timeout(BUSY_TIMEOUT)?;
        run_nothing(&connection)?;
        connection.pragma_update(None, "foreign_keys", true)?;
        // Check the version before WAL mode, which writes to the file.
        migrate(&connection, MIGRATIONS)?;
        connection.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        Ok(Self { connection })
    }

    /// A transaction that takes the write lock at once, so that what it reads
    /// cannot change before it writes.
    fn write(&mut self) -> Result<Write<'_>> {
        Write::begin(&self.connection)
    }

    /// Runs several changes as one. They all happen, or none does, and another
    /// copy of JobHelm that uses the same file waits until the end.
    ///
    /// # Errors
    ///
    /// What the work returns. Nothing was changed then.
    pub fn at_once<T, E: From<StoreError>>(
        &mut self,
        work: impl FnOnce(&mut Self) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let ends = Ends::begin(&self.connection)?;
        // A panic must not leave the change open for whoever uses the store next.
        let done = catch_unwind(AssertUnwindSafe(|| work(self)));
        match done {
            Ok(Ok(value)) => match ends.commit(&self.connection) {
                Ok(()) => Ok(value),
                Err(error) => {
                    ends.roll_back(&self.connection);
                    Err(error.into())
                }
            },
            Ok(Err(error)) => {
                ends.roll_back(&self.connection);
                Err(error)
            }
            Err(panic) => {
                ends.roll_back(&self.connection);
                resume_unwind(panic)
            }
        }
    }

    /// Moves everything into the one file, before the program ends.
    pub fn tidy_up(&mut self) -> Result<()> {
        self.connection.execute_batch("PRAGMA optimize")?;
        // Another copy that is still open can keep this from finishing. Then the
        // rest stays in the second file, which is just as safe.
        self.connection
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    /// Writes a complete copy of the database to a new file. Never overwrites.
    pub fn backup(&self, to: &Path) -> Result<()> {
        let Some(name) = to.to_str() else {
            return Err(StoreError::Invalid(
                "JobHelm cannot use that file name. Choose a simpler one.".into(),
            ));
        };
        // Creating the file first means nothing can appear there in between.
        // SQLite accepts an empty file as the target.
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(to).map_err(|error| match error.kind() {
            std::io::ErrorKind::AlreadyExists => StoreError::Conflict(format!(
                "There is already a file at {name}. Choose another name."
            )),
            _ => error.into(),
        })?;
        let copied = self
            .connection
            .execute("VACUUM INTO ?1", [name])
            .map_err(StoreError::from)
            .and_then(|_| Ok(file.sync_all()?));
        if copied.is_err() {
            drop(file);
            // The copy is incomplete and ours. The first error is the one to report.
            let _ = fs::remove_file(to);
        }
        copied
    }

    /// Reads a setting. `None` when it was never saved.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let value: Option<String> = self
            .connection
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?;
        value.map(|value| decode(key, &value)).transpose()
    }

    /// Saves a setting, replacing what was there.
    pub fn put<T: Serialize>(&mut self, key: &str, value: &T) -> Result<()> {
        let value = serde_json::to_string(value).map_err(|source| StoreError::Setting {
            key: key.to_owned(),
            source,
        })?;
        self.connection.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Forgets a setting. Forgetting one that is not there is fine.
    pub fn remove(&mut self, key: &str) -> Result<()> {
        self.connection
            .execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }

    /// Settings whose key starts with `prefix`, in key order, without the prefix.
    ///
    /// One key per item means that two running copies of JobHelm never overwrite
    /// each other's items, as they would with a list under one key.
    pub fn list<T: DeserializeOwned>(&self, prefix: &str) -> Result<Vec<(String, T)>> {
        let mut statement = self.connection.prepare(
            "SELECT key, value FROM settings
             WHERE substr(key, 1, length(?1)) = ?1 ORDER BY key",
        )?;
        let rows = statement.query_map([prefix], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (key, value) = row?;
            let value = decode(&key, &value)?;
            Ok((key[prefix.len()..].to_owned(), value))
        })
        .collect()
    }
}

fn decode<T: DeserializeOwned>(key: &str, value: &str) -> Result<T> {
    serde_json::from_str(value).map_err(|source| StoreError::Setting {
        key: key.to_owned(),
        source,
    })
}

/// Switches off everything in a database file that could run by itself. JobHelm
/// uses no triggers and no views, so one that is there came from someone else.
fn run_nothing(connection: &Connection) -> Result<()> {
    for (part, allowed) in [
        (DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false),
        (DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false),
        (DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false),
        (DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true),
    ] {
        connection.set_db_config(part, allowed)?;
    }
    Ok(())
}

/// The day it is, where the user is.
fn local_today() -> jiff::civil::Date {
    sql::local_day(Timestamp::now())
}

/// Refuses a change that was based on an older version of what is stored. The
/// user may have changed it in another window since, and that must not be lost.
fn check_based_on(stored: Timestamp, based_on: Timestamp) -> Result<()> {
    if stored.as_microsecond() == based_on.as_microsecond() {
        return Ok(());
    }
    Err(StoreError::Conflict(
        "This was changed in another window since you opened it. Look at the newest version, \
         then make your change again."
            .into(),
    ))
}

/// Runs the steps this database has not had yet, all or nothing. A step can make
/// a table again without removing what refers to it.
fn migrate(connection: &Connection, steps: &[&str]) -> Result<()> {
    let links: bool = connection.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
    connection.pragma_update(None, "foreign_keys", false)?;
    let done = take_steps(connection, steps);
    connection.pragma_update(None, "foreign_keys", links)?;
    done
}

fn take_steps(connection: &Connection, steps: &[&str]) -> Result<()> {
    let transaction = Write::begin(connection)?;
    let version: i64 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let done = usize::try_from(version).map_err(|_| StoreError::TooNew)?;
    let pending = steps.get(done..).ok_or(StoreError::TooNew)?;
    for step in pending {
        transaction.execute_batch(step)?;
    }
    if !pending.is_empty() {
        let latest = i64::try_from(steps.len()).map_err(|_| StoreError::TooNew)?;
        transaction.pragma_update(None, "user_version", latest)?;
    }
    transaction.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(connection: &Connection) -> i64 {
        connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn an_older_database_gets_only_the_steps_it_lacks_and_keeps_its_data() {
        let connection = Connection::open_in_memory().unwrap();
        migrate(&connection, MIGRATIONS).unwrap();
        connection
            .execute("INSERT INTO settings VALUES ('theme', '\"dark\"')", [])
            .unwrap();
        let first = version(&connection);

        let mut steps = MIGRATIONS.to_vec();
        steps.push("ALTER TABLE settings ADD COLUMN note TEXT NOT NULL DEFAULT 'none';");
        migrate(&connection, &steps).unwrap();

        assert_eq!(version(&connection), first + 1);
        let row: (String, String) = connection
            .query_row("SELECT value, note FROM settings", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(row, ("\"dark\"".into(), "none".into()));
    }

    #[test]
    fn jobs_from_the_first_version_count_as_listed_when_first_seen() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("jobhelm.db");
        let old = Connection::open(&path).unwrap();
        migrate(&old, &MIGRATIONS[..1]).unwrap();
        old.execute(
            "INSERT INTO jobs (source, external_id, company, title, url, location, description,
                 search_text, listed_on, first_seen)
             VALUES ('remotive', '1', 'Acme', 'Nurse', 'https://x.example', '', '', 'nurse',
                 '2026-06-01', 1000000)",
            [],
        )
        .unwrap();
        drop(old);

        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.jobs(&JobQuery::default()).unwrap().total, 1);
        let moment = |second| jiff::Timestamp::from_second(second).unwrap();
        let mut close = |since| store.close_unlisted("remotive", moment(since), moment(9));
        assert_eq!(close(1).unwrap(), 0);
        assert_eq!(close(2).unwrap(), 1);
    }

    #[test]
    fn a_failed_step_leaves_the_database_as_it_was() {
        let connection = Connection::open_in_memory().unwrap();
        migrate(&connection, MIGRATIONS).unwrap();
        let before = version(&connection);

        let mut steps = MIGRATIONS.to_vec();
        steps.push("DROP TABLE settings;");
        steps.push("THIS IS NOT SQL;");
        assert!(migrate(&connection, &steps).is_err());

        assert_eq!(version(&connection), before);
        connection
            .execute("INSERT INTO settings VALUES ('still', '1')", [])
            .unwrap();
    }
}
