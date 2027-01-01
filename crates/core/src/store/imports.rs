//! Applications brought in from a spreadsheet, all at once and undone at once.

use std::collections::HashMap;

use jiff::{Timestamp, civil::Date};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Result, Store, StoreError, applications, sql::At};
use crate::{ApplicationDraft, Stage, matching::company_key};

/// The same company and role this many days apart is taken to be a new try.
const SAME_TRY_DAYS: i32 = 30;

/// What an import added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ImportDone {
    /// The import, to undo it. `None` when nothing was added.
    #[ts(type = "number | null")]
    pub id: Option<i64>,
    /// Applications that were added.
    pub added: u32,
    /// Applications left out because they were there already.
    pub duplicates: u32,
}

/// The last import, which can still be undone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ImportRecord {
    /// The import.
    #[ts(type = "number")]
    pub id: i64,
    /// The file it came from.
    pub file_name: String,
    /// When it happened.
    #[ts(type = "string")]
    pub at: Timestamp,
    /// Its applications that are still there.
    pub applications: u32,
}

/// What undoing an import did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ImportUndone {
    /// Applications that were removed.
    pub removed: u32,
    /// Applications that stay, because the user has worked on them since.
    pub kept: u32,
}

/// An application from a file, and what the file says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// The application.
    pub draft: ApplicationDraft,
    /// A stage that it plainly went through before, such as the interview in
    /// "rejected after interview".
    pub before: Option<Stage>,
    /// Add it even when it looks like one that is there. The user said so.
    pub anyway: bool,
}

/// What an application from a file seems to be a second copy of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Duplicate {
    /// An application that is stored.
    Stored,
    /// An earlier one in the same list, by its place in it.
    Earlier(usize),
}

impl Store {
    /// For each application from a file, what it seems to be a copy of.
    pub fn duplicates(&self, items: &[&Imported]) -> Result<Vec<Option<Duplicate>>> {
        let mut known = Known::read(&self.connection)?;
        let places = items.iter().enumerate();
        Ok(places
            .map(|(place, item)| known.add(&item.draft, item.anyway, Duplicate::Earlier(place)))
            .collect())
    }

    /// Adds applications from a file, all or nothing. Copies are left out,
    /// unless the user wants them anyway.
    pub fn import(
        &mut self,
        file_name: &str,
        items: &[Imported],
        now: Timestamp,
    ) -> Result<ImportDone> {
        let transaction = self.write()?;
        let mut known = Known::read(&transaction)?;
        transaction.execute(
            "INSERT INTO imports (file_name, at) VALUES (?1, ?2)",
            params![file_name, At(now)],
        )?;
        let id = transaction.last_insert_rowid();
        let (mut added, mut duplicates) = (0, 0);
        for (place, item) in items.iter().enumerate() {
            let draft = applications::checked(&item.draft)?;
            let copy = known.add(&draft, item.anyway, Duplicate::Earlier(place));
            if copy.is_some() && !item.anyway {
                duplicates += 1;
                continue;
            }
            let closed_early = matches!(draft.stage, Stage::Rejected | Stage::Withdrawn);
            let from_file = applications::FromFile {
                import_id: id,
                before: item.before,
                path_unknown: closed_early && item.before.is_none(),
            };
            applications::insert(&transaction, &draft, Some(from_file), now)?;
            added += 1;
        }
        if added == 0 {
            // Dropping the transaction forgets the import.
            return Ok(ImportDone {
                id: None,
                added,
                duplicates,
            });
        }
        transaction.commit()?;
        Ok(ImportDone {
            id: Some(id),
            added,
            duplicates,
        })
    }

    /// The last import, while it has applications left to undo.
    pub fn last_import(&self) -> Result<Option<ImportRecord>> {
        Ok(self
            .connection
            .query_row(
                "SELECT i.id, i.file_name, i.at, count(*)
                 FROM imports i JOIN applications a ON a.import_id = i.id
                 GROUP BY i.id ORDER BY i.id DESC LIMIT 1",
                [],
                |row| {
                    Ok(ImportRecord {
                        id: row.get(0)?,
                        file_name: row.get(1)?,
                        at: row.get::<_, At>(2)?.0,
                        applications: row.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// Takes back an import. An application the user has worked on since, or
    /// linked a person to, stays: undo must not lose what they entered.
    pub fn undo_import(&mut self, id: i64) -> Result<ImportUndone> {
        let transaction = self.write()?;
        let removed = transaction.execute(
            "DELETE FROM applications
             WHERE import_id = ?1 AND updated_at = created_at
                 AND NOT EXISTS (
                     SELECT 1 FROM application_people l WHERE l.application_id = applications.id
                 )",
            [id],
        )?;
        let kept: u32 = transaction.query_row(
            "SELECT count(*) FROM applications WHERE import_id = ?1",
            [id],
            |row| row.get(0),
        )?;
        // Applications that stay are ordinary ones from now on.
        let found = transaction.execute("DELETE FROM imports WHERE id = ?1", [id])?;
        if found == 0 {
            return Err(StoreError::NotFound("import"));
        }
        transaction.commit()?;
        Ok(ImportUndone {
            removed: u32::try_from(removed).unwrap_or(u32::MAX),
            kept,
        })
    }
}

/// The applications that are there, by company and role.
struct Known(HashMap<(String, String), Vec<Try>>);

/// One time that someone applied for a role.
struct Try {
    link: String,
    applied_on: Option<Date>,
    origin: Duplicate,
}

impl Known {
    fn read(connection: &Connection) -> Result<Self> {
        let mut known = Self(HashMap::new());
        for application in applications::all(connection)? {
            known.add(&application.draft, true, Duplicate::Stored);
        }
        Ok(known)
    }

    /// Adds an application, and says what it seems to be a copy of.
    ///
    /// The company and the role must be the same. Two different links are then
    /// two applications, and so are two dates far apart. One that is left out as
    /// a copy is not compared with later ones: they would point to nothing.
    fn add(
        &mut self,
        draft: &ApplicationDraft,
        anyway: bool,
        origin: Duplicate,
    ) -> Option<Duplicate> {
        let new = Try {
            link: draft.url.trim().trim_end_matches('/').to_owned(),
            applied_on: draft.applied_on,
            origin,
        };
        let key = (
            or_as_written(company_key(&draft.company), &draft.company),
            or_as_written(role_key(&draft.role), &draft.role),
        );
        let tries = self.0.entry(key).or_default();
        let same = tries.iter().find(|before| before.is_same(&new));
        let copy_of = same.map(|before| before.origin);
        if copy_of.is_none() || anyway {
            tries.push(new);
        }
        copy_of
    }
}

impl Try {
    fn is_same(&self, other: &Self) -> bool {
        if !self.link.is_empty() && !other.link.is_empty() && self.link != other.link {
            return false;
        }
        match (self.applied_on, other.applied_on) {
            (Some(one), Some(other)) => (one - other).get_days().abs() <= SAME_TRY_DAYS,
            // Without both dates there is no sign that it is another try.
            _ => true,
        }
    }
}

/// The words of a role. "C", "C++", and "C#" are different jobs.
fn role_key(role: &str) -> String {
    role.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '+' | '#'))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A name made of signs only has no words, and is compared as it is.
fn or_as_written(key: String, name: &str) -> String {
    if key.is_empty() {
        name.trim().to_lowercase()
    } else {
        key
    }
}
