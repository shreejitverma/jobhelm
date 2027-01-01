//! A change that is made completely or not at all.

use std::ops::Deref;

use rusqlite::Connection;

use super::Result;

/// How a change starts and ends. One inside another is part of it.
#[derive(Clone, Copy)]
pub(super) struct Ends {
    begin: &'static str,
    commit: &'static str,
    roll_back: &'static str,
}

impl Ends {
    /// The whole change takes the write lock at once, so that what it reads
    /// cannot change before it writes, in this program or in another.
    const OUTER: Self = Self {
        begin: "BEGIN IMMEDIATE",
        commit: "COMMIT",
        roll_back: "ROLLBACK",
    };
    const INNER: Self = Self {
        begin: "SAVEPOINT part",
        commit: "RELEASE part",
        roll_back: "ROLLBACK TO part; RELEASE part",
    };

    pub(super) fn begin(connection: &Connection) -> Result<Self> {
        let ends = if connection.is_autocommit() {
            Self::OUTER
        } else {
            Self::INNER
        };
        connection.execute_batch(ends.begin)?;
        Ok(ends)
    }

    pub(super) fn commit(self, connection: &Connection) -> Result<()> {
        connection.execute_batch(self.commit)?;
        Ok(())
    }

    pub(super) fn roll_back(self, connection: &Connection) {
        // SQLite may have done so by itself, as on a full disk. If this fails,
        // the next change fails too, and closing the file rolls back.
        if !connection.is_autocommit() {
            let _ = connection.execute_batch(self.roll_back);
        }
    }
}

/// A running change. Dropped without [`Write::commit`], it never happened.
pub(super) struct Write<'a> {
    connection: &'a Connection,
    ends: Option<Ends>,
}

impl<'a> Write<'a> {
    pub(super) fn begin(connection: &'a Connection) -> Result<Self> {
        Ok(Self {
            connection,
            ends: Some(Ends::begin(connection)?),
        })
    }

    pub(super) fn commit(mut self) -> Result<()> {
        if let Some(ends) = self.ends {
            ends.commit(self.connection)?;
        }
        self.ends = None;
        Ok(())
    }
}

impl Deref for Write<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        self.connection
    }
}

impl Drop for Write<'_> {
    fn drop(&mut self) {
        if let Some(ends) = self.ends {
            ends.roll_back(self.connection);
        }
    }
}
