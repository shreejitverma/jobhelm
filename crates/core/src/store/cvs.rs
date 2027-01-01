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
    /// Applications it was sent with.
    pub applications: u32,
}

const COLUMNS: &str = "c.id, c.name, c.file_name, c.is_main, c.updated_at, \
     (SELECT count(*) FROM applications a WHERE a.cv_id = c.id)";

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
                |row| Ok((info_from_row(row)?, row.get(6)?)),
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

    /// Removes a CV. Applications keep its name. When it was the main one, the
    /// one changed last takes its place.
    pub fn delete_cv(&mut self, id: i64) -> Result<()> {
        let transaction = self.write()?;
        find(&transaction, id)?;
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

fn info_from_row(row: &Row<'_>) -> rusqlite::Result<CvInfo> {
    Ok(CvInfo {
        id: row.get(0)?,
        name: row.get(1)?,
        file_name: row.get(2)?,
        is_main: row.get(3)?,
        updated_at: row.get::<_, At>(4)?.0,
        applications: row.get(5)?,
    })
}
