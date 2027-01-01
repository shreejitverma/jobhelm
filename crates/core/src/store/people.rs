//! People the user knows, and who could help with which application.

use jiff::{Timestamp, ToSpan, civil::Date};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Result, Store, StoreError, applications, check_based_on,
    sql::{At, Code, Day, local_day},
    write::Write,
};
use crate::{Stage, matching::company_key};

/// Days after asking for a referral before the one reminder.
const REMIND_AFTER_DAYS: i32 = 7;
/// Days after which it is too late to be useful, and the reminder goes away.
const REMIND_UNTIL_DAYS: i32 = 21;
/// Stages in which a referral can still help.
const REMIND_IN: [Stage; 2] = [Stage::Saved, Stage::Applied];

/// What the user records about a person.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct PersonDraft {
    /// Their name.
    pub name: String,
    /// Where they work; empty when not known.
    pub company: String,
    /// What they do there.
    pub role: String,
    /// How the user knows them.
    pub known_from: String,
    /// How to reach them. JobHelm only shows it, and never contacts anyone.
    pub contact: String,
    /// Free text.
    pub notes: String,
}

/// A person the user knows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Person {
    /// Local id.
    #[ts(type = "number")]
    pub id: i64,
    /// What the user recorded.
    #[serde(flatten)]
    pub draft: PersonDraft,
    /// Applications they are linked to.
    pub links: Vec<PersonLink>,
    /// When anything about them last changed.
    #[ts(type = "string")]
    pub updated_at: Timestamp,
}

/// A person and an application they could help with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct PersonLink {
    /// The application.
    #[ts(type = "number")]
    pub application_id: i64,
    /// When the user asked them for a referral, if they did.
    #[ts(type = "string | null")]
    pub asked_on: Option<Date>,
    /// The day of the reminder about that. `None` when there will be none, as
    /// for an application that has moved on, or a request from long ago.
    #[ts(type = "string | null")]
    pub reminder_on: Option<Date>,
}

/// A referral the user asked for about a week ago. It is shown once, and goes
/// away by itself when it is no longer useful.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct FollowUp {
    /// The person.
    #[ts(type = "number")]
    pub person_id: i64,
    /// Their name.
    pub name: String,
    /// The application.
    #[ts(type = "number")]
    pub application_id: i64,
    /// The employer.
    pub company: String,
    /// The role.
    pub role: String,
    /// When the user asked.
    #[ts(type = "string")]
    pub asked_on: Date,
}

impl Store {
    /// Everyone, by name.
    pub fn people(&self) -> Result<Vec<Person>> {
        select(&self.connection, "?1 IS NULL", None)
    }

    /// People at a company, whichever way its name is written.
    pub fn people_at(&self, company: &str) -> Result<Vec<Person>> {
        let key = company_key(company);
        if key.is_empty() {
            return Ok(Vec::new());
        }
        select(&self.connection, "company_key = ?1", Some(&key))
    }

    /// Records a person.
    pub fn add_person(&mut self, draft: &PersonDraft, now: Timestamp) -> Result<Person> {
        let draft = checked(draft)?;
        self.connection.execute(
            "INSERT INTO people (name, company, company_key, role, known_from, contact, notes,
                 created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                draft.name,
                draft.company,
                company_key(&draft.company),
                draft.role,
                draft.known_from,
                draft.contact,
                draft.notes,
                At(now),
            ],
        )?;
        find(&self.connection, self.connection.last_insert_rowid())
    }

    /// Replaces what is recorded about a person. `based_on` is the
    /// [`Person::updated_at`] that the user was looking at.
    pub fn update_person(
        &mut self,
        id: i64,
        draft: &PersonDraft,
        based_on: Timestamp,
        now: Timestamp,
    ) -> Result<Person> {
        let draft = checked(draft)?;
        let transaction = self.write()?;
        check_based_on(find(&transaction, id)?.updated_at, based_on)?;
        transaction.execute(
            "UPDATE people SET name = ?2, company = ?3, company_key = ?4, role = ?5,
                 known_from = ?6, contact = ?7, notes = ?8, updated_at = ?9
             WHERE id = ?1",
            params![
                id,
                draft.name,
                draft.company,
                company_key(&draft.company),
                draft.role,
                draft.known_from,
                draft.contact,
                draft.notes,
                At(now),
            ],
        )?;
        let person = find(&transaction, id)?;
        transaction.commit()?;
        Ok(person)
    }

    /// Forgets a person.
    ///
    /// `based_on` is the [`Person::updated_at`] that the user was looking at, so
    /// that notes added in another window are not lost unseen.
    pub fn delete_person(&mut self, id: i64, based_on: Timestamp) -> Result<()> {
        let transaction = self.write()?;
        check_based_on(find(&transaction, id)?.updated_at, based_on)?;
        transaction.execute("DELETE FROM people WHERE id = ?1", [id])?;
        transaction.commit()?;
        Ok(())
    }

    /// Links a person to an application. One who is linked stays as they are.
    pub fn link_person(
        &mut self,
        person_id: i64,
        application_id: i64,
        now: Timestamp,
    ) -> Result<Person> {
        let transaction = self.write()?;
        link(&transaction, person_id, application_id, now)?;
        let person = find(&transaction, person_id)?;
        transaction.commit()?;
        Ok(person)
    }

    /// Records when the user asked a person for a referral, or with `None` that
    /// they did not after all. Another date starts the wait for the reminder
    /// again. Links the person when they are not.
    pub fn set_asked(
        &mut self,
        person_id: i64,
        application_id: i64,
        asked_on: Option<Date>,
        now: Timestamp,
    ) -> Result<Person> {
        let transaction = self.write()?;
        link(&transaction, person_id, application_id, now)?;
        let changed = transaction.execute(
            "UPDATE application_people SET follow_up_done = 0, asked_on = ?3
             WHERE application_id = ?1 AND person_id = ?2 AND asked_on IS NOT ?3",
            params![application_id, person_id, asked_on.map(Day)],
        )?;
        if changed > 0 {
            touch(&transaction, person_id, application_id, now)?;
        }
        let person = find(&transaction, person_id)?;
        transaction.commit()?;
        Ok(person)
    }

    /// Takes a person off an application, with the day they were asked. Fine when they
    /// were not on it. `based_on` is the version of the person that the user saw.
    pub fn unlink_person(
        &mut self,
        person_id: i64,
        application_id: i64,
        based_on: Timestamp,
        now: Timestamp,
    ) -> Result<()> {
        let transaction = self.write()?;
        check_based_on(find(&transaction, person_id)?.updated_at, based_on)?;
        let removed = transaction.execute(
            "DELETE FROM application_people WHERE application_id = ?1 AND person_id = ?2",
            params![application_id, person_id],
        )?;
        if removed > 0 {
            touch(&transaction, person_id, application_id, now)?;
        }
        transaction.commit()
    }

    /// The user has seen the reminder. It does not come back.
    pub fn finish_follow_up(&mut self, person_id: i64, application_id: i64) -> Result<()> {
        let changed = self.connection.execute(
            "UPDATE application_people SET follow_up_done = 1
             WHERE application_id = ?1 AND person_id = ?2",
            params![application_id, person_id],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound("reminder"));
        }
        Ok(())
    }

    /// Referrals asked for about a week ago, oldest first. Only while the
    /// application has not moved on: after that, asking again helps nobody.
    pub(super) fn follow_ups(&self, today: Date) -> Result<Vec<FollowUp>> {
        let day = |days: i32| today.saturating_sub(days.days());
        Ok(self
            .connection
            .prepare(
                "SELECT p.id, p.name, a.id, a.company, a.role, l.asked_on
                 FROM application_people l
                 JOIN people p ON p.id = l.person_id
                 JOIN applications a ON a.id = l.application_id
                 WHERE l.follow_up_done = 0 AND l.asked_on BETWEEN ?1 AND ?2
                     AND a.stage IN (?3, ?4)
                 ORDER BY l.asked_on, p.id",
            )?
            .query_map(
                params![
                    Day(day(REMIND_UNTIL_DAYS)),
                    Day(day(REMIND_AFTER_DAYS)),
                    Code(REMIND_IN[0]),
                    Code(REMIND_IN[1]),
                ],
                |row| {
                    Ok(FollowUp {
                        person_id: row.get(0)?,
                        name: row.get(1)?,
                        application_id: row.get(2)?,
                        company: row.get(3)?,
                        role: row.get(4)?,
                        asked_on: row.get::<_, Day>(5)?.0,
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?)
    }
}

fn link(
    transaction: &Write<'_>,
    person_id: i64,
    application_id: i64,
    now: Timestamp,
) -> Result<()> {
    find(transaction, person_id)?;
    applications::find(transaction, application_id)?;
    let added = transaction.execute(
        "INSERT INTO application_people (application_id, person_id) VALUES (?1, ?2)
         ON CONFLICT (application_id, person_id) DO NOTHING",
        params![application_id, person_id],
    )?;
    if added > 0 {
        touch(transaction, person_id, application_id, now)?;
    }
    Ok(())
}

/// What ties a person and an application is part of both, so a page that does
/// not show it yet must not remove either.
fn touch(
    transaction: &Write<'_>,
    person_id: i64,
    application_id: i64,
    now: Timestamp,
) -> Result<()> {
    for (table, id) in [("people", person_id), ("applications", application_id)] {
        transaction.execute(
            &format!("UPDATE {table} SET updated_at = max(?2, updated_at + 1) WHERE id = ?1"),
            params![id, At(now)],
        )?;
    }
    Ok(())
}

fn checked(draft: &PersonDraft) -> Result<PersonDraft> {
    let trim = |text: &str| text.trim().to_owned();
    let draft = PersonDraft {
        name: trim(&draft.name),
        company: trim(&draft.company),
        role: trim(&draft.role),
        known_from: trim(&draft.known_from),
        contact: trim(&draft.contact),
        notes: trim(&draft.notes),
    };
    if draft.name.is_empty() {
        return Err(StoreError::Invalid("Add the person's name.".into()));
    }
    Ok(draft)
}

fn find(connection: &Connection, id: i64) -> Result<Person> {
    select(connection, "id = ?1", Some(&id))?
        .pop()
        .ok_or(StoreError::NotFound("person"))
}

/// People that fit a condition on one value, with their links.
fn select(
    connection: &Connection,
    condition: &str,
    value: Option<&dyn rusqlite::ToSql>,
) -> Result<Vec<Person>> {
    let mut people: Vec<Person> = connection
        .prepare(&format!(
            "SELECT id, name, company, role, known_from, contact, notes, updated_at
             FROM people WHERE {condition} ORDER BY name COLLATE NOCASE, id"
        ))?
        .query_map(params![value], |row| {
            Ok(Person {
                id: row.get(0)?,
                draft: PersonDraft {
                    name: row.get(1)?,
                    company: row.get(2)?,
                    role: row.get(3)?,
                    known_from: row.get(4)?,
                    contact: row.get(5)?,
                    notes: row.get(6)?,
                },
                links: Vec::new(),
                updated_at: row.get::<_, At>(7)?.0,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut links = connection.prepare_cached(
        "SELECT l.application_id, l.asked_on, l.follow_up_done, a.stage
         FROM application_people l JOIN applications a ON a.id = l.application_id
         WHERE l.person_id = ?1 ORDER BY l.application_id",
    )?;
    let today = local_day(Timestamp::now());
    for person in &mut people {
        person.links = links
            .query_map([person.id], |row| {
                let asked_on = row.get::<_, Option<Day>>(1)?.map(|day| day.0);
                let (is_done, stage) = (row.get::<_, bool>(2)?, row.get::<_, Code<_>>(3)?.0);
                let last_day = today.saturating_sub(REMIND_UNTIL_DAYS.days());
                let reminder_on = asked_on
                    .filter(|on| !is_done && *on >= last_day && REMIND_IN.contains(&stage))
                    .map(|on| on.saturating_add(REMIND_AFTER_DAYS.days()));
                Ok(PersonLink {
                    application_id: row.get(0)?,
                    asked_on,
                    reminder_on,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
    }
    Ok(people)
}
