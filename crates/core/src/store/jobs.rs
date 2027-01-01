//! Postings.

use std::collections::{HashMap, HashSet};

use jiff::{Span, Timestamp};
use rusqlite::{OptionalExtension, Row, Transaction, params, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Result, Store, StoreError,
    sql::{At, Code, Day, local_day},
};
use crate::{Job, Level, Posting, Workplace};

/// What one read of a board changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct BoardOutcome {
    /// Postings never seen before.
    pub added: u32,
    /// Postings that changed, or that came back after closing.
    pub updated: u32,
    /// Postings the board no longer lists. Always 0 after a partial read.
    pub closed: u32,
}

/// Which postings to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct JobQuery {
    /// Words that must all appear in the title, company, location, or description.
    pub text: String,
    /// Only these levels; empty means any.
    pub levels: Vec<Level>,
    /// Only these workplaces; empty means any.
    pub workplaces: Vec<Workplace>,
    /// Only postings at most this many days old. A posting without a date
    /// counts from the day JobHelm first saw it.
    pub posted_within_days: Option<u32>,
    /// Also postings that are no longer listed.
    pub include_closed: bool,
    /// Also postings the user hid.
    pub include_hidden: bool,
    /// How many to return, at most [`JobQuery::MAX_LIMIT`].
    pub limit: u32,
    /// How many to skip.
    pub offset: u32,
}

impl JobQuery {
    /// The most postings one page can hold.
    pub const MAX_LIMIT: u32 = 500;
}

impl Default for JobQuery {
    fn default() -> Self {
        Self {
            text: String::new(),
            levels: Vec::new(),
            workplaces: Vec::new(),
            posted_within_days: None,
            include_closed: false,
            include_hidden: false,
            limit: 50,
            offset: 0,
        }
    }
}

/// Part of a longer list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Page<T> {
    /// The items on this page.
    pub items: Vec<T>,
    /// How many there are on all pages.
    pub total: u32,
}

const COLUMNS: &str = "j.id, j.source, j.external_id, j.company, j.title, j.url, j.location, \
     j.workplace, j.level, j.posted_on, j.description, j.first_seen, j.closed_at, j.hidden, a.id, \
     j.pay";
const TABLES: &str = "jobs j LEFT JOIN applications a ON a.job_id = j.id";

impl Store {
    /// Stores what a board published. When `complete` is true, postings it no
    /// longer lists are marked closed; after a partial read nothing is closed.
    pub fn record_board(
        &mut self,
        source: &str,
        postings: &[Posting],
        complete: bool,
        now: Timestamp,
    ) -> Result<BoardOutcome> {
        if let Some(stray) = postings.iter().find(|posting| posting.source != source) {
            return Err(StoreError::Invalid(format!(
                "A job from {} arrived while reading {source}. Nothing was saved.",
                stray.source
            )));
        }
        let transaction = self.write()?;
        let mut outcome = BoardOutcome::default();
        let mut listed = HashSet::with_capacity(postings.len());
        for posting in postings {
            // Some boards list a posting twice. The first one counts.
            if !listed.insert(posting.external_id.as_str()) {
                continue;
            }
            match stored(&transaction, posting)? {
                None => {
                    insert(&transaction, posting, now)?;
                    outcome.added += 1;
                }
                Some(job) if job.closed_at.is_some() || job.posting != *posting => {
                    update(&transaction, &job, posting)?;
                    outcome.updated += 1;
                }
                Some(_) => {}
            }
        }
        if complete {
            for (id, external_id) in open_postings(&transaction, source)? {
                if !listed.contains(external_id.as_str()) {
                    transaction.execute(
                        "UPDATE jobs SET closed_at = ?2 WHERE id = ?1",
                        params![id, At(now)],
                    )?;
                    outcome.closed += 1;
                }
            }
        }
        transaction.commit()?;
        Ok(outcome)
    }

    /// Postings that fit the query, newest first.
    pub fn jobs(&self, query: &JobQuery) -> Result<Page<Job>> {
        let (filter, mut values) = filter(query)?;
        let total = self.connection.query_row(
            &format!("SELECT count(*) FROM jobs j WHERE {filter}"),
            params_from_iter(&values),
            |row| row.get(0),
        )?;
        values.push(i64::from(query.limit.min(JobQuery::MAX_LIMIT)).into());
        values.push(i64::from(query.offset).into());
        let items = self
            .connection
            .prepare(&format!(
                "SELECT {COLUMNS} FROM {TABLES} WHERE {filter}
                 ORDER BY j.listed_on DESC, j.id DESC LIMIT ? OFFSET ?"
            ))?
            .query_map(params_from_iter(&values), job_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Page { items, total })
    }

    /// One posting.
    pub fn job(&self, id: i64) -> Result<Option<Job>> {
        Ok(self
            .connection
            .query_row(
                &format!("SELECT {COLUMNS} FROM {TABLES} WHERE j.id = ?1"),
                [id],
                job_from_row,
            )
            .optional()?)
    }

    /// The newest posting with exactly this link.
    pub fn job_by_url(&self, url: &str) -> Result<Option<Job>> {
        Ok(self
            .connection
            .query_row(
                &format!("SELECT {COLUMNS} FROM {TABLES} WHERE j.url = ?1 ORDER BY j.id DESC"),
                [url],
                job_from_row,
            )
            .optional()?)
    }

    /// Hides a posting from the list, or shows it again.
    pub fn set_hidden(&mut self, job_id: i64, hidden: bool) -> Result<()> {
        let changed = self.connection.execute(
            "UPDATE jobs SET hidden = ?2 WHERE id = ?1",
            params![job_id, hidden],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound("job"));
        }
        Ok(())
    }

    /// How many postings each board lists now, by board key.
    pub fn open_jobs(&self) -> Result<HashMap<String, u32>> {
        Ok(self
            .connection
            .prepare("SELECT source, count(*) FROM jobs WHERE closed_at IS NULL GROUP BY source")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
}

/// The `WHERE` part for a query, and its values in order.
fn filter(query: &JobQuery) -> Result<(String, Vec<Value>)> {
    let mut clauses = vec!["1".to_owned()];
    let mut values: Vec<Value> = Vec::new();
    for word in query.text.to_lowercase().split_whitespace() {
        clauses.push("instr(j.search_text, ?) > 0".into());
        values.push(word.to_owned().into());
    }
    one_of("j.level", &query.levels, &mut clauses, &mut values)?;
    one_of("j.workplace", &query.workplaces, &mut clauses, &mut values)?;
    if let Some(days) = query.posted_within_days {
        // Further back than the calendar goes means no limit.
        let since = Span::new()
            .try_days(days)
            .and_then(|span| local_day(Timestamp::now()).checked_sub(span));
        if let Ok(since) = since {
            clauses.push("j.listed_on >= ?".into());
            values.push(since.to_string().into());
        }
    }
    if !query.include_closed {
        clauses.push("j.closed_at IS NULL".into());
    }
    if !query.include_hidden {
        clauses.push("j.hidden = 0".into());
    }
    Ok((clauses.join(" AND "), values))
}

fn one_of<T: Serialize + Copy>(
    column: &str,
    wanted: &[T],
    clauses: &mut Vec<String>,
    values: &mut Vec<Value>,
) -> Result<()> {
    if wanted.is_empty() {
        return Ok(());
    }
    let marks = vec!["?"; wanted.len()].join(", ");
    clauses.push(format!("{column} IN ({marks})"));
    for item in wanted {
        values.push(Code(*item).to_value()?);
    }
    Ok(())
}

fn stored(transaction: &Transaction<'_>, posting: &Posting) -> Result<Option<Job>> {
    Ok(transaction
        .prepare_cached(&format!(
            "SELECT {COLUMNS} FROM {TABLES} WHERE j.source = ?1 AND j.external_id = ?2"
        ))?
        .query_row(params![posting.source, posting.external_id], job_from_row)
        .optional()?)
}

fn insert(transaction: &Transaction<'_>, posting: &Posting, now: Timestamp) -> Result<()> {
    transaction
        .prepare_cached(
            "INSERT INTO jobs (source, external_id, company, title, url, location, workplace,
                 level, posted_on, description, search_text, listed_on, first_seen, pay)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )?
        .execute(params![
            posting.source,
            posting.external_id,
            posting.company,
            posting.title,
            posting.url,
            posting.location,
            posting.workplace.map(Code),
            posting.level.map(Code),
            posting.posted_on.map(Day),
            posting.description,
            search_text(posting),
            listed_on(posting, now),
            At(now),
            posting.pay,
        ])?;
    Ok(())
}

fn update(transaction: &Transaction<'_>, job: &Job, posting: &Posting) -> Result<()> {
    transaction
        .prepare_cached(
            "UPDATE jobs SET company = ?2, title = ?3, url = ?4, location = ?5, workplace = ?6,
                 level = ?7, posted_on = ?8, description = ?9, search_text = ?10, listed_on = ?11,
                 closed_at = NULL, pay = ?12
             WHERE id = ?1",
        )?
        .execute(params![
            job.id,
            posting.company,
            posting.title,
            posting.url,
            posting.location,
            posting.workplace.map(Code),
            posting.level.map(Code),
            posting.posted_on.map(Day),
            posting.description,
            search_text(posting),
            listed_on(posting, job.first_seen),
            posting.pay,
        ])?;
    Ok(())
}

fn open_postings(transaction: &Transaction<'_>, source: &str) -> Result<Vec<(i64, String)>> {
    Ok(transaction
        .prepare("SELECT id, external_id FROM jobs WHERE source = ?1 AND closed_at IS NULL")?
        .query_map([source], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

/// SQLite only ignores case for English letters, so the text is lowered here.
fn search_text(posting: &Posting) -> String {
    [
        &posting.title,
        &posting.company,
        &posting.location,
        &posting.description,
    ]
    .map(|text| text.to_lowercase())
    .join("\n")
}

fn listed_on(posting: &Posting, first_seen: Timestamp) -> Day {
    Day(posting.posted_on.unwrap_or_else(|| local_day(first_seen)))
}

fn job_from_row(row: &Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: row.get(0)?,
        posting: Posting {
            source: row.get(1)?,
            external_id: row.get(2)?,
            company: row.get(3)?,
            title: row.get(4)?,
            url: row.get(5)?,
            location: row.get(6)?,
            workplace: row.get::<_, Option<Code<_>>>(7)?.map(|code| code.0),
            level: row.get::<_, Option<Code<_>>>(8)?.map(|code| code.0),
            posted_on: row.get::<_, Option<Day>>(9)?.map(|day| day.0),
            description: row.get(10)?,
            pay: row.get(15)?,
        },
        first_seen: row.get::<_, At>(11)?.0,
        closed_at: row.get::<_, Option<At>>(12)?.map(|at| at.0),
        hidden: row.get(13)?,
        application_id: row.get(14)?,
    })
}
