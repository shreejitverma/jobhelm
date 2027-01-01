//! Applications brought in from a spreadsheet, all at once and undone at once.

use std::collections::{HashMap, HashSet};

use jiff::{Timestamp, civil::Date};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{Result, Store, StoreError, applications, sql::At};
use crate::{ApplicationDraft, matching::company_key, matching::words};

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

impl Store {
    /// For each draft, whether it is an application that is there already or
    /// that came earlier in the same list.
    pub fn duplicates(&self, drafts: &[ApplicationDraft]) -> Result<Vec<bool>> {
        let mut known = Known::read(&self.connection)?;
        Ok(drafts.iter().map(|draft| !known.add(draft)).collect())
    }

    /// Adds applications from a file, all or nothing. Duplicates are left out.
    pub fn import(
        &mut self,
        file_name: &str,
        drafts: &[ApplicationDraft],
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
        for draft in drafts {
            let draft = applications::checked(draft)?;
            if known.add(&draft) {
                applications::insert(&transaction, &draft, Some(id), now)?;
                added += 1;
            } else {
                duplicates += 1;
            }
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

/// The applications that are there, in a form that is quick to compare.
struct Known {
    links: HashSet<String>,
    /// When each role at each company was applied for.
    tries: HashMap<(String, String), Vec<Option<Date>>>,
}

impl Known {
    fn read(connection: &Connection) -> Result<Self> {
        let mut known = Self {
            links: HashSet::new(),
            tries: HashMap::new(),
        };
        for application in applications::all(connection)? {
            known.add(&application.draft);
        }
        Ok(known)
    }

    /// Adds an application. False when it was there already.
    fn add(&mut self, draft: &ApplicationDraft) -> bool {
        let link = draft.url.trim().trim_end_matches('/').to_lowercase();
        if !link.is_empty() && !self.links.insert(link) {
            return false;
        }
        let key = (company_key(&draft.company), words(&draft.role).join(" "));
        let tries = self.tries.entry(key).or_default();
        let same_try = |before: &Option<Date>| match (before, draft.applied_on) {
            (Some(before), Some(now)) => (now - *before).get_days().abs() <= SAME_TRY_DAYS,
            // Without both dates there is no sign that it is another try.
            _ => true,
        };
        if tries.iter().any(same_try) {
            return false;
        }
        tries.push(draft.applied_on);
        true
    }
}
