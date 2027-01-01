//! Applications and the history of their stages.

use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::{
    Result, Store, StoreError,
    sql::{At, Code, Day},
    write::Write,
};
use crate::{Application, ApplicationDraft, ApplicationUpdate, Stage, StageChange};

const COLUMNS: &str = "id, job_id, company, role, url, stage, applied_on, next_action, \
     next_action_on, notes, created_at, updated_at, found_through, worked_there_before, cv_id, \
     cv_name";

impl Store {
    /// Starts tracking an application.
    pub fn add_application(
        &mut self,
        draft: &ApplicationDraft,
        now: Timestamp,
    ) -> Result<Application> {
        let draft = checked(draft)?;
        let transaction = self.write()?;
        check_job(&transaction, draft.job_id, None)?;
        check_cv(&transaction, draft.cv_id)?;
        let id = insert(&transaction, &draft, None, now)?;
        let application = find(&transaction, id)?;
        transaction.commit()?;
        Ok(application)
    }

    /// Replaces what the user recorded. A new stage is added to the history. An
    /// Undo takes the change of stage it reverses out of the history instead.
    ///
    /// Refused when the application changed after the version the update was
    /// made from, since that would undo a change the user has not seen. An Undo
    /// of a stage is refused too when that is not the newest change of stage.
    pub fn update_application(
        &mut self,
        id: i64,
        update: &ApplicationUpdate,
        now: Timestamp,
    ) -> Result<Application> {
        let draft = checked(&update.draft)?;
        let transaction = self.write()?;
        let before = find(&transaction, id)?;
        if before.draft == draft {
            return Ok(before);
        }
        check_version(&before, update.updated_at)?;
        check_job(&transaction, draft.job_id, Some(id))?;
        check_cv(&transaction, draft.cv_id)?;
        save(&transaction, id, &draft, now)?;
        if before.draft.stage != draft.stage {
            let (old, new) = (before.draft.stage, draft.stage);
            match update.undoes {
                None => record_change(&transaction, id, Some(old), new, now, false)?,
                Some(at) => take_back_change(&transaction, id, old, new, at)?,
            }
        }
        let application = find(&transaction, id)?;
        transaction.commit()?;
        Ok(application)
    }

    /// Forgets an application and its history. Refused when it changed after
    /// `updated_at`, the version the user was looking at.
    pub fn delete_application(&mut self, id: i64, updated_at: Timestamp) -> Result<()> {
        let transaction = self.write()?;
        check_version(&find(&transaction, id)?, updated_at)?;
        transaction.execute("DELETE FROM applications WHERE id = ?1", [id])?;
        transaction.commit()?;
        Ok(())
    }

    /// Every application, the most recently changed first.
    pub fn applications(&self) -> Result<Vec<Application>> {
        all(&self.connection)
    }

    /// The stages an application went through, oldest first.
    pub fn history(&self, application_id: i64) -> Result<Vec<StageChange>> {
        find(&self.connection, application_id)?;
        Ok(self
            .connection
            .prepare(
                "SELECT from_stage, to_stage, at, by_email FROM history
                 WHERE application_id = ?1 ORDER BY id",
            )?
            .query_map([application_id], |row| {
                Ok(StageChange {
                    from: row.get::<_, Option<Code<_>>>(0)?.map(|code| code.0),
                    to: row.get::<_, Code<_>>(1)?.0,
                    at: row.get::<_, At>(2)?.0,
                    by_email: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}

/// What is known about an application that comes from a file.
#[derive(Clone, Copy)]
pub(super) struct FromFile {
    pub import_id: i64,
    /// The stage it went through before the one it is in, when the file says so.
    pub before: Option<Stage>,
    /// It is closed, and the file does not say how far it got.
    pub path_unknown: bool,
}

/// Adds an application and the start of its history.
pub(super) fn insert(
    transaction: &Write<'_>,
    draft: &ApplicationDraft,
    from_file: Option<FromFile>,
    now: Timestamp,
) -> Result<i64> {
    transaction
        .prepare_cached(
            "INSERT INTO applications (job_id, company, role, url, stage, applied_on, next_action,
                 next_action_on, notes, created_at, updated_at, found_through,
                 worked_there_before, cv_id, cv_name, import_id, path_unknown)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10, ?11, ?12, ?13,
                 (SELECT name FROM cvs WHERE id = ?13), ?14, ?15)",
        )?
        .execute(params![
            draft.job_id,
            draft.company,
            draft.role,
            draft.url,
            Code(draft.stage),
            draft.applied_on.map(Day),
            draft.next_action,
            draft.next_action_on.map(Day),
            draft.notes,
            At(now),
            draft.found_through.map(Code),
            draft.worked_there_before,
            draft.cv_id,
            from_file.map(|file| file.import_id),
            from_file.is_some_and(|file| file.path_unknown),
        ])?;
    let id = transaction.last_insert_rowid();
    let before = from_file.and_then(|file| file.before);
    if let Some(before) = before {
        record_change(transaction, id, None, before, now, false)?;
    }
    record_change(transaction, id, before, draft.stage, now, false)?;
    Ok(id)
}

fn check_cv(transaction: &Write<'_>, cv_id: Option<i64>) -> Result<()> {
    let Some(cv_id) = cv_id else {
        return Ok(());
    };
    let found = transaction
        .query_row("SELECT 1 FROM cvs WHERE id = ?1", [cv_id], |_| Ok(()))
        .optional()?;
    found.ok_or(StoreError::NotFound("CV"))
}

/// Refuses a change that was made from an older version: it would undo what the
/// user has not seen.
fn check_version(stored: &Application, seen: Timestamp) -> Result<()> {
    if stored.updated_at == seen {
        return Ok(());
    }
    Err(changed_since())
}

fn changed_since() -> StoreError {
    StoreError::Conflict(
        "This application changed after you opened it, so JobHelm left it as it is. Look at it \
         now, then make your change again."
            .into(),
    )
}

/// The draft with stray spaces removed, or what is wrong with it.
pub(super) fn checked(draft: &ApplicationDraft) -> Result<ApplicationDraft> {
    let trim = |text: &str| text.trim().to_owned();
    let draft = ApplicationDraft {
        company: trim(&draft.company),
        role: trim(&draft.role),
        url: trim(&draft.url),
        next_action: trim(&draft.next_action),
        notes: trim(&draft.notes),
        ..draft.clone()
    };
    if draft.company.is_empty() {
        return Err(StoreError::Invalid("Add the company name.".into()));
    }
    if draft.role.is_empty() {
        return Err(StoreError::Invalid("Add the role.".into()));
    }
    let scheme = draft.url.to_lowercase();
    if !draft.url.is_empty() && !scheme.starts_with("https://") && !scheme.starts_with("http://") {
        return Err(StoreError::Invalid(
            "The link must start with https:// or http://.".into(),
        ));
    }
    Ok(draft)
}

/// A posting must exist, and can have one application only.
fn check_job(transaction: &Write<'_>, job_id: Option<i64>, application: Option<i64>) -> Result<()> {
    let Some(job_id) = job_id else {
        return Ok(());
    };
    let owner: Option<Option<i64>> = transaction
        .query_row(
            "SELECT a.id FROM jobs j LEFT JOIN applications a ON a.job_id = j.id WHERE j.id = ?1",
            [job_id],
            |row| row.get(0),
        )
        .optional()?;
    match owner {
        None => Err(StoreError::NotFound("job")),
        Some(Some(owner)) if Some(owner) != application => Err(StoreError::Conflict(
            "You already have an application for this job.".into(),
        )),
        Some(_) => Ok(()),
    }
}

pub(super) fn all(connection: &Connection) -> Result<Vec<Application>> {
    Ok(connection
        .prepare(&format!(
            "SELECT {COLUMNS} FROM applications ORDER BY updated_at DESC, id DESC"
        ))?
        .query_map([], application_from_row)?
        .collect::<rusqlite::Result<_>>()?)
}

pub(super) fn find(connection: &Connection, id: i64) -> Result<Application> {
    connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM applications WHERE id = ?1"),
            [id],
            application_from_row,
        )
        .optional()?
        .ok_or(StoreError::NotFound("application"))
}

pub(super) fn save(
    transaction: &Write<'_>,
    id: i64,
    draft: &ApplicationDraft,
    now: Timestamp,
) -> Result<()> {
    transaction.execute(
        "UPDATE applications SET job_id = ?2, company = ?3, role = ?4, url = ?5, stage = ?6,
             applied_on = ?7, next_action = ?8, next_action_on = ?9, notes = ?10, updated_at = ?11,
             found_through = ?12, worked_there_before = ?13, cv_id = ?14,
             -- The name of a CV that was removed since stays, until another is chosen.
             cv_name = CASE
                 WHEN ?14 IS NOT NULL THEN (SELECT name FROM cvs WHERE id = ?14)
                 WHEN cv_id IS NULL THEN cv_name
             END
         WHERE id = ?1",
        params![
            id,
            draft.job_id,
            draft.company,
            draft.role,
            draft.url,
            Code(draft.stage),
            draft.applied_on.map(Day),
            draft.next_action,
            draft.next_action_on.map(Day),
            draft.notes,
            At(now),
            draft.found_through.map(Code),
            draft.worked_there_before,
            draft.cv_id,
        ],
    )?;
    Ok(())
}

pub(super) fn record_change(
    transaction: &Write<'_>,
    application_id: i64,
    from: Option<Stage>,
    to: Stage,
    at: Timestamp,
    by_email: bool,
) -> Result<()> {
    transaction.execute(
        "INSERT INTO history (application_id, from_stage, to_stage, at, by_email)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![application_id, from.map(Code), Code(to), At(at), by_email],
    )?;
    Ok(())
}

/// Removes the change that led from `back_to` to `undone`, as long as it is the
/// newest one.
fn take_back_change(
    transaction: &Write<'_>,
    application_id: i64,
    undone: Stage,
    back_to: Stage,
    at: Timestamp,
) -> Result<()> {
    let removed = transaction.execute(
        "DELETE FROM history
         WHERE id = (SELECT max(id) FROM history WHERE application_id = ?1)
             AND from_stage = ?2 AND to_stage = ?3 AND at = ?4",
        params![application_id, Code(back_to), Code(undone), At(at)],
    )?;
    if removed == 1 {
        Ok(())
    } else {
        Err(changed_since())
    }
}

fn application_from_row(row: &Row<'_>) -> rusqlite::Result<Application> {
    Ok(Application {
        id: row.get(0)?,
        draft: ApplicationDraft {
            job_id: row.get(1)?,
            company: row.get(2)?,
            role: row.get(3)?,
            url: row.get(4)?,
            stage: row.get::<_, Code<_>>(5)?.0,
            applied_on: row.get::<_, Option<Day>>(6)?.map(|day| day.0),
            next_action: row.get(7)?,
            next_action_on: row.get::<_, Option<Day>>(8)?.map(|day| day.0),
            notes: row.get(9)?,
            found_through: row.get::<_, Option<Code<_>>>(12)?.map(|code| code.0),
            worked_there_before: row.get(13)?,
            cv_id: row.get(14)?,
        },
        cv_name: row.get(15)?,
        created_at: row.get::<_, At>(10)?.0,
        updated_at: row.get::<_, At>(11)?.0,
    })
}
