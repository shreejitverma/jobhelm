//! Saved CVs. One of them is the main one.

use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use ts_rs::TS;

use super::{Result, Store, StoreError, check_based_on, sql::At};

/// A saved CV, without what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvInfo {
    /// Local id.
    #[ts(type = "number")]
    pub id: i64,
    /// What the user calls it. No two have the same name.
    pub name: String,
    /// The file it came from; empty for pasted text.
    pub file_name: String,
    /// The one that is used unless another is chosen. There is always one.
    pub is_main: bool,
    /// When its text was last replaced.
    #[ts(type = "string")]
    pub updated_at: Timestamp,
    /// When its text or one of its notes last changed.
    #[ts(type = "string")]
    pub changed_at: Timestamp,
    /// Applications it was sent with.
    pub applications: u32,
}

/// What the user remembered when asked a question about their work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvAnswer {
    /// The question, word for word.
    pub question: String,
    /// The user's own notes.
    pub answer: String,
    /// When they were last changed.
    #[ts(type = "string")]
    pub updated_at: Timestamp,
}

const COLUMNS: &str = "c.id, c.name, c.file_name, c.is_main, c.updated_at, \
     (SELECT count(*) FROM applications a WHERE a.cv_id = c.id), \
     max(c.updated_at, \
         ifnull((SELECT max(n.updated_at) FROM cv_answers n WHERE n.cv_id = c.id), 0))";

impl Store {
    /// Every saved CV, the main one first and then by name.
    pub fn cvs(&self) -> Result<Vec<CvInfo>> {
        Ok(self
            .connection
            .prepare(&format!(
                "SELECT {COLUMNS} FROM cvs c ORDER BY c.is_main DESC, c.name COLLATE NOCASE"
            ))?
            .query_map([], info_from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// A CV and what it holds: this one, or the main one.
    pub fn cv<T: DeserializeOwned>(&self, id: Option<i64>) -> Result<Option<(CvInfo, T)>> {
        let found: Option<(CvInfo, String)> = self
            .connection
            .query_row(
                &format!(
                    "SELECT {COLUMNS}, c.content FROM cvs c
                     WHERE CASE WHEN ?1 IS NULL THEN c.is_main = 1 ELSE c.id = ?1 END"
                ),
                [id],
                |row| Ok((info_from_row(row)?, row.get(7)?)),
            )
            .optional()?;
        let Some((info, content)) = found else {
            return match id {
                Some(_) => Err(StoreError::NotFound("CV")),
                None => Ok(None),
            };
        };
        let content = super::decode(&info.name, &content)?;
        Ok(Some((info, content)))
    }

    /// Saves another CV. The first one is the main one. A name that is taken
    /// gets a number.
    pub fn add_cv<T: Serialize>(
        &mut self,
        name: &str,
        file_name: &str,
        content: &T,
        now: Timestamp,
    ) -> Result<CvInfo> {
        let name = checked_name(name)?;
        let content = encode(&name, content)?;
        let transaction = self.write()?;
        let name = free_name(&transaction, &name)?;
        transaction.execute(
            "INSERT INTO cvs (name, file_name, content, is_main, created_at, updated_at)
             VALUES (?1, ?2, ?3, NOT EXISTS (SELECT 1 FROM cvs), ?4, ?4)",
            params![name, file_name, content, At(now)],
        )?;
        let info = find(&transaction, transaction.last_insert_rowid())?;
        transaction.commit()?;
        Ok(info)
    }

    /// Replaces what a CV says, and keeps its name. `based_on` is the
    /// [`CvInfo::updated_at`] that the user was looking at.
    pub fn replace_cv<T: Serialize>(
        &mut self,
        id: i64,
        file_name: &str,
        content: &T,
        based_on: Timestamp,
        now: Timestamp,
    ) -> Result<CvInfo> {
        let content = encode(file_name, content)?;
        let transaction = self.write()?;
        check_based_on(find(&transaction, id)?.updated_at, based_on)?;
        transaction.execute(
            "UPDATE cvs SET file_name = ?2, content = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, file_name, content, At(now)],
        )?;
        let info = find(&transaction, id)?;
        transaction.commit()?;
        Ok(info)
    }

    /// Gives a CV another name.
    pub fn rename_cv(&mut self, id: i64, name: &str) -> Result<CvInfo> {
        let name = checked_name(name)?;
        let transaction = self.write()?;
        find(&transaction, id)?;
        let taken: bool = transaction.query_row(
            "SELECT EXISTS (SELECT 1 FROM cvs WHERE name = ?2 AND id <> ?1)",
            params![id, name],
            |row| row.get(0),
        )?;
        if taken {
            return Err(StoreError::Conflict(format!(
                "You already have a CV called \"{name}\". Choose another name."
            )));
        }
        transaction.execute("UPDATE cvs SET name = ?2 WHERE id = ?1", params![id, name])?;
        transaction.execute(
            "UPDATE applications SET cv_name = ?2 WHERE cv_id = ?1",
            params![id, name],
        )?;
        let info = find(&transaction, id)?;
        transaction.commit()?;
        Ok(info)
    }

    /// Makes a CV the one that is used unless another is chosen.
    pub fn set_main_cv(&mut self, id: i64) -> Result<CvInfo> {
        let transaction = self.write()?;
        find(&transaction, id)?;
        transaction.execute("UPDATE cvs SET is_main = 0 WHERE is_main = 1", [])?;
        transaction.execute("UPDATE cvs SET is_main = 1 WHERE id = ?1", [id])?;
        let info = find(&transaction, id)?;
        transaction.commit()?;
        Ok(info)
    }

    /// The user's notes for a CV, by question.
    pub fn cv_answers(&self, id: i64) -> Result<Vec<CvAnswer>> {
        find(&self.connection, id)?;
        Ok(self
            .connection
            .prepare(
                "SELECT question, answer, updated_at FROM cv_answers
                 WHERE cv_id = ?1 ORDER BY question",
            )?
            .query_map([id], answer_from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps a note for a CV; an empty one is removed. `based_on` is when the
    /// note that was shown had changed, or `None` when there was none.
    pub fn set_cv_answer(
        &mut self,
        id: i64,
        question: &str,
        answer: &str,
        based_on: Option<Timestamp>,
        now: Timestamp,
    ) -> Result<Option<CvAnswer>> {
        let transaction = self.write()?;
        find(&transaction, id)?;
        let stored = |transaction: &Transaction<'_>| -> Result<Option<CvAnswer>> {
            Ok(transaction
                .query_row(
                    "SELECT question, answer, updated_at FROM cv_answers
                     WHERE cv_id = ?1 AND question = ?2",
                    params![id, question],
                    answer_from_row,
                )
                .optional()?)
        };
        let before = stored(&transaction)?;
        // A note that appeared or went away since counts as a change too.
        let never = Timestamp::UNIX_EPOCH;
        check_based_on(
            before.map_or(never, |before| before.updated_at),
            based_on.unwrap_or(never),
        )?;
        if answer.trim().is_empty() {
            transaction.execute(
                "DELETE FROM cv_answers WHERE cv_id = ?1 AND question = ?2",
                params![id, question],
            )?;
        } else {
            transaction.execute(
                "INSERT INTO cv_answers (cv_id, question, answer, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (cv_id, question) DO UPDATE SET
                     answer = excluded.answer, updated_at = excluded.updated_at",
                params![id, question, answer.trim(), At(now)],
            )?;
        }
        let after = stored(&transaction)?;
        transaction.commit()?;
        Ok(after)
    }

    /// Removes a CV. Applications keep its name. When it was the main one, the
    /// one changed last takes its place.
    ///
    /// `based_on` is the [`CvInfo::changed_at`] that the user was looking at,
    /// since the notes go with the CV.
    pub fn delete_cv(&mut self, id: i64, based_on: Timestamp) -> Result<()> {
        let transaction = self.write()?;
        check_based_on(find(&transaction, id)?.changed_at, based_on)?;
        transaction.execute("DELETE FROM cvs WHERE id = ?1", [id])?;
        transaction.execute(
            "UPDATE cvs SET is_main = 1
             WHERE id = (SELECT id FROM cvs ORDER BY updated_at DESC, id DESC LIMIT 1)
                 AND NOT EXISTS (SELECT 1 FROM cvs WHERE is_main = 1)",
            [],
        )?;
        transaction.commit()?;
        Ok(())
    }
}

fn checked_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(StoreError::Invalid("Give the CV a name.".into()));
    }
    Ok(name.to_owned())
}

/// The name, or the first of "name 2", "name 3" that no CV has.
fn free_name(transaction: &Transaction<'_>, name: &str) -> Result<String> {
    let mut taken = transaction.prepare("SELECT EXISTS (SELECT 1 FROM cvs WHERE name = ?1)")?;
    let mut candidate = name.to_owned();
    let mut number = 2;
    while taken.query_row([&candidate], |row| row.get(0))? {
        candidate = format!("{name} {number}");
        number += 1;
    }
    Ok(candidate)
}

fn encode<T: Serialize>(name: &str, content: &T) -> Result<String> {
    serde_json::to_string(content).map_err(|source| StoreError::Setting {
        key: name.to_owned(),
        source,
    })
}

fn find(connection: &Connection, id: i64) -> Result<CvInfo> {
    connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM cvs c WHERE c.id = ?1"),
            [id],
            info_from_row,
        )
        .optional()?
        .ok_or(StoreError::NotFound("CV"))
}

fn answer_from_row(row: &Row<'_>) -> rusqlite::Result<CvAnswer> {
    Ok(CvAnswer {
        question: row.get(0)?,
        answer: row.get(1)?,
        updated_at: row.get::<_, At>(2)?.0,
    })
}

fn info_from_row(row: &Row<'_>) -> rusqlite::Result<CvInfo> {
    Ok(CvInfo {
        id: row.get(0)?,
        name: row.get(1)?,
        file_name: row.get(2)?,
        is_main: row.get(3)?,
        updated_at: row.get::<_, At>(4)?.0,
        applications: row.get(5)?,
        changed_at: row.get::<_, At>(6)?.0,
    })
}
