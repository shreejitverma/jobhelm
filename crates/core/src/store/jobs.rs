//! Postings.

use std::collections::{HashMap, HashSet};

use jiff::{SignedDuration, Span, Timestamp};
use rusqlite::{OptionalExtension, Row, params, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Result, Store, StoreError, check_based_on,
    sql::{At, Code, Day, local_day},
    write::Write,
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
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a filter of its own"
)]
pub struct JobQuery {
    /// Words that must all appear in the title, company, location, or description.
    pub text: String,
    /// Only these levels; empty means any.
    pub levels: Vec<Level>,
    /// Also postings that do not state a level, which come after the others.
    /// Without `levels`, only those.
    pub unstated_level: bool,
    /// Only these workplaces; empty means any.
    pub workplaces: Vec<Workplace>,
    /// Only postings at most this many days old. A posting without a date
    /// counts from the day JobHelm first saw it.
    pub posted_within_days: Option<u32>,
    /// Only postings whose employer published the pay in a field of its own.
    pub states_pay: bool,
    /// The published locations, sorted by how they fit the place the user typed.
    /// `None` means any. The program works this out. Those of `elsewhere` are
    /// only counted, unless the field of that name below asks for them.
    #[serde(skip)]
    #[ts(skip)]
    pub locations: Option<Locations>,
    /// Also postings that look like they are in other places, after all the others.
    /// Only with `locations`.
    pub elsewhere: bool,
    /// Also postings that are no longer listed.
    pub include_closed: bool,
    /// Also postings the user hid.
    pub include_hidden: bool,
    /// How many to return, at most [`JobQuery::MAX_LIMIT`].
    pub limit: u32,
    /// How many to skip.
    pub offset: u32,
}

/// A location as postings write it, and where they say the work is done.
pub type Whereabouts = (String, Option<Workplace>);

/// Every location, exactly as published, by how it fits the place the user wants.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locations {
    /// There for sure.
    pub sure: Vec<Whereabouts>,
    /// Perhaps there, such as "Remote". Their jobs come after those.
    pub unclear: Vec<Whereabouts>,
    /// Somewhere else, as far as JobHelm can tell.
    pub elsewhere: Vec<Whereabouts>,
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
            unstated_level: false,
            workplaces: Vec::new(),
            posted_within_days: None,
            states_pay: false,
            locations: None,
            elsewhere: false,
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
    /// How many of them come after the others because their location is unclear.
    pub unclear: u32,
    /// When levels were asked for: how many postings fit everything else, but do
    /// not state a level. They count in `total` only when they were asked for.
    pub unstated_level: u32,
    /// When a place was asked for: how many postings fit everything else, but look
    /// like they are somewhere else. They count in `total` only when they were
    /// asked for.
    pub elsewhere: u32,
}

/// More words than anyone searches for. SQLite refuses very many.
const MAX_WORDS: usize = 50;

const COLUMNS: &str = "j.id, j.source, j.external_id, j.company, j.title, j.url, j.location, \
     j.workplace, j.level, j.posted_on, j.description, j.first_seen, j.closed_at, j.hidden, a.id, \
     j.pay, j.described_at";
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
        let transaction = self.write()?;
        let outcome = record(&transaction, source, postings, complete, now)?;
        transaction.commit()?;
        Ok(outcome)
    }

    /// Stores what a board published that the user does not watch. Its jobs
    /// are kept closed, except those that were open: the user added them.
    ///
    /// `removed_at` is when the board was removed, which closed its jobs. Those
    /// are then closed at `now` instead, so that [`Store::reopen_board`] opens
    /// them all. After a `complete` read, the ones it did not list stay behind.
    pub fn record_unwatched(
        &mut self,
        source: &str,
        postings: &[Posting],
        complete: bool,
        removed_at: Option<Timestamp>,
        now: Timestamp,
    ) -> Result<BoardOutcome> {
        let transaction = self.write()?;
        let added: Vec<i64> = open_postings(&transaction, source)?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let outcome = record(&transaction, source, postings, false, now)?;
        transaction.execute(
            "UPDATE jobs SET closed_at = ?2 WHERE source = ?1 AND closed_at IS NULL
                 AND id NOT IN (SELECT value FROM json_each(?3))",
            params![source, At(now), serde_json::json!(added).to_string()],
        )?;
        if let Some(removed_at) = removed_at.filter(|_| !complete) {
            transaction.execute(
                "UPDATE jobs SET closed_at = ?2 WHERE source = ?1 AND closed_at = ?3",
                params![source, At(now), At(removed_at)],
            )?;
        }
        transaction.commit()?;
        Ok(outcome)
    }

    /// Closes postings that no read has listed since `since`, and returns how
    /// many. This is for feeds of recent jobs, whose reads are never complete.
    pub fn close_unlisted(
        &mut self,
        source: &str,
        since: Timestamp,
        now: Timestamp,
    ) -> Result<u32> {
        let closed = self.connection.execute(
            "UPDATE jobs SET closed_at = ?3
             WHERE source = ?1 AND closed_at IS NULL AND last_listed < ?2",
            params![source, At(since), At(now)],
        )?;
        Ok(u32::try_from(closed).unwrap_or(u32::MAX))
    }

    /// Closes every open posting of a board, for when it is no longer followed.
    pub fn close_board(&mut self, source: &str, now: Timestamp) -> Result<()> {
        self.connection.execute(
            "UPDATE jobs SET closed_at = ?2 WHERE source = ?1 AND closed_at IS NULL",
            params![source, At(now)],
        )?;
        Ok(())
    }

    /// Undoes [`Store::close_board`], which happened at `closed_at`. Postings
    /// that closed before that stay closed. Returns the ones it opened.
    pub fn reopen_board(&mut self, source: &str, closed_at: Timestamp) -> Result<Vec<i64>> {
        let mut update = self.connection.prepare(
            "UPDATE jobs SET closed_at = NULL WHERE source = ?1 AND closed_at = ?2 RETURNING id",
        )?;
        let opened = update.query_map(params![source, At(closed_at)], |row| row.get(0))?;
        Ok(opened.collect::<rusqlite::Result<_>>()?)
    }

    /// Closes these postings again, and no others of their board.
    pub fn close_jobs(&mut self, ids: &[i64], now: Timestamp) -> Result<()> {
        for id in ids {
            self.connection.execute(
                "UPDATE jobs SET closed_at = ?2 WHERE id = ?1 AND closed_at IS NULL",
                params![id, At(now)],
            )?;
        }
        Ok(())
    }

    /// Opens one posting of a board that is not watched, as it is stored, and shows it.
    pub fn open_job(&mut self, id: i64) -> Result<()> {
        self.connection.execute(
            "UPDATE jobs SET closed_at = NULL, hidden = 0 WHERE id = ?1",
            [id],
        )?;
        Ok(())
    }

    /// True when a posting was listed by the read at `read_at`, and is closed only
    /// because its board was not watched at `closed_at`.
    pub fn was_listed(&self, id: i64, read_at: Timestamp, closed_at: Timestamp) -> Result<bool> {
        Ok(self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM jobs WHERE id = ?1 AND last_listed = ?2 AND closed_at = ?3)",
            params![id, At(read_at), At(closed_at)],
            |row| row.get(0),
        )?)
    }

    /// Stores one posting, and returns it with whether it is new. One with the
    /// same source and id is brought up to date, opens again, and is shown.
    pub fn add_job(&mut self, posting: &Posting, now: Timestamp) -> Result<(Job, bool)> {
        let mut posting = posting.clone();
        let transaction = self.write()?;
        let before = stored(&transaction, &posting)?;
        if let Some(job) = &before {
            if posting.location.is_empty() {
                posting.location.clone_from(&job.posting.location);
            }
            update(&transaction, job, &posting)?;
        } else {
            insert(&transaction, &posting, now)?;
        }
        let posting = &posting;
        transaction.execute(
            "UPDATE jobs SET described_at = ?3, hidden = 0 WHERE source = ?1 AND external_id = ?2",
            params![posting.source, posting.external_id, At(now)],
        )?;
        let job = stored(&transaction, posting)?.ok_or(StoreError::NotFound("job"))?;
        transaction.commit()?;
        Ok((job, before.is_none()))
    }

    /// The posting with this id, and those whose id is this one, a space, and
    /// more. Oldest first.
    pub fn jobs_named(&self, source: &str, external_id: &str) -> Result<Vec<Job>> {
        Ok(self
            .connection
            .prepare(&format!(
                "SELECT {COLUMNS} FROM {TABLES}
                 WHERE j.source = ?1 AND (j.external_id = ?2
                     OR substr(j.external_id, 1, length(?2) + 1) = ?2 || ' ')
                 ORDER BY j.id"
            ))?
            .query_map([source, external_id], job_from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Removes a posting the user added. One with an application stays, since
    /// its text is part of what the user applied to. `based_on` is the
    /// [`Job::described_at`] that the user was looking at.
    pub fn delete_job(
        &mut self,
        job_id: i64,
        source: &str,
        based_on: Option<Timestamp>,
    ) -> Result<()> {
        let never = Timestamp::UNIX_EPOCH;
        let transaction = self.write()?;
        let found: Option<(Option<i64>, Option<At>)> = transaction
            .query_row(
                "SELECT a.id, j.described_at FROM jobs j LEFT JOIN applications a ON a.job_id = j.id
                 WHERE j.id = ?1 AND j.source = ?2",
                params![job_id, source],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match found {
            None => return Err(StoreError::NotFound("job")),
            Some((Some(_), _)) => {
                return Err(StoreError::Conflict(
                    "You have an application for this job. Delete that first.".into(),
                ));
            }
            Some((None, described_at)) => check_based_on(
                described_at.map_or(never, |at| at.0),
                based_on.unwrap_or(never),
            )?,
        }
        transaction.execute("DELETE FROM jobs WHERE id = ?1", [job_id])?;
        transaction.commit()?;
        Ok(())
    }

    /// Marks one posting as no longer listed, and returns it.
    pub fn close_job(&mut self, job_id: i64, now: Timestamp) -> Result<Job> {
        self.connection.execute(
            "UPDATE jobs SET closed_at = ?2 WHERE id = ?1 AND closed_at IS NULL",
            params![job_id, At(now)],
        )?;
        self.job(job_id)?.ok_or(StoreError::NotFound("job"))
    }

    /// Notes that a service is asked for a description. False when it was asked
    /// less than `pause` ago. Writing that down first means that a second click,
    /// or a second copy of JobHelm, does not ask again.
    pub fn claim_description(
        &mut self,
        job_id: i64,
        pause: SignedDuration,
        now: Timestamp,
    ) -> Result<bool> {
        let since = now.checked_sub(pause).unwrap_or(Timestamp::MIN);
        // A time in the future means the clock was wrong then.
        let claimed = self.connection.execute(
            "UPDATE jobs SET description_asked_at = ?2
             WHERE id = ?1 AND (description_asked_at IS NULL
                 OR description_asked_at NOT BETWEEN ?3 AND ?2)",
            params![job_id, At(now), At(since)],
        )?;
        Ok(claimed > 0)
    }

    /// Every location that a posting has, with each workplace that goes with it.
    pub fn locations(&self) -> Result<Vec<Whereabouts>> {
        Ok(self
            .connection
            .prepare("SELECT DISTINCT location, workplace FROM jobs")?
            .query_map([], |row| {
                let workplace: Option<Code<Workplace>> = row.get(1)?;
                Ok((row.get(0)?, workplace.map(|code| code.0)))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Keeps a description that was fetched on its own, because the board's list
    /// leaves it out. Later reads of that list do not remove it.
    pub fn set_description(
        &mut self,
        job_id: i64,
        description: &str,
        now: Timestamp,
    ) -> Result<Job> {
        let transaction = self.write()?;
        let find = || -> Result<Job> {
            transaction
                .query_row(
                    &format!("SELECT {COLUMNS} FROM {TABLES} WHERE j.id = ?1"),
                    [job_id],
                    job_from_row,
                )
                .optional()?
                .ok_or(StoreError::NotFound("job"))
        };
        let mut posting = find()?.posting;
        description.clone_into(&mut posting.description);
        transaction.execute(
            "UPDATE jobs SET description = ?2, search_text = ?3, described_at = ?4 WHERE id = ?1",
            params![job_id, posting.description, search_text(&posting), At(now)],
        )?;
        let job = find()?;
        transaction.commit()?;
        Ok(job)
    }

    /// Postings that fit the query, newest first. Those that do not state a
    /// level come after those that do, and those whose location is unclear after
    /// those in the right place. Places elsewhere are at the end, when asked for.
    pub fn jobs(&self, query: &JobQuery) -> Result<Page<Job>> {
        let places: Vec<(Option<&[Whereabouts]>, PlacePart)> = match &query.locations {
            None => vec![(None, PlacePart::Sure)],
            Some(places) => vec![
                (Some(places.sure.as_slice()), PlacePart::Sure),
                (Some(places.unclear.as_slice()), PlacePart::Unclear),
                (Some(places.elsewhere.as_slice()), PlacePart::Elsewhere),
            ],
        };
        let levels: &[LevelPart] = match (query.levels.is_empty(), query.unstated_level) {
            (true, false) => &[LevelPart::Any],
            (true, true) => &[LevelPart::Unstated],
            (false, _) => &[LevelPart::Stated, LevelPart::Unstated],
        };
        let mut page = Page {
            items: Vec::new(),
            total: 0,
            unclear: 0,
            unstated_level: 0,
            elsewhere: 0,
        };
        let limit = query.limit.min(JobQuery::MAX_LIMIT) as usize;
        // One part after the other: sorting them together would read every posting.
        for (locations, place) in places {
            let is_elsewhere = place == PlacePart::Elsewhere;
            for level in levels {
                let is_unstated = *level == LevelPart::Unstated;
                let has_level = !is_unstated || query.unstated_level;
                let has_place = !is_elsewhere || query.elsewhere;
                let is_wanted = has_level && has_place;
                let room = if is_wanted {
                    limit - page.items.len()
                } else {
                    0
                };
                let offset = query.offset.saturating_sub(page.total);
                let (items, total) = self.part(query, locations, *level, room, offset)?;
                page.items.extend(items);
                page.unstated_level += if is_unstated && has_place { total } else { 0 };
                page.elsewhere += if is_elsewhere && has_level { total } else { 0 };
                if is_wanted {
                    page.total += total;
                    page.unclear += if place == PlacePart::Unclear {
                        total
                    } else {
                        0
                    };
                }
            }
        }
        Ok(page)
    }

    /// Some postings of one part of a list, and how many that part has.
    fn part(
        &self,
        query: &JobQuery,
        locations: Option<&[Whereabouts]>,
        level: LevelPart,
        limit: usize,
        offset: u32,
    ) -> Result<(Vec<Job>, u32)> {
        if locations.is_some_and(<[Whereabouts]>::is_empty) {
            return Ok((Vec::new(), 0));
        }
        let (filter, mut values) = filter(query, locations, level)?;
        let total: u32 = self.connection.query_row(
            &format!("SELECT count(*) FROM jobs j WHERE {filter}"),
            params_from_iter(&values),
            |row| row.get(0),
        )?;
        if limit == 0 || offset >= total {
            return Ok((Vec::new(), total));
        }
        values.push(i64::try_from(limit).unwrap_or(i64::MAX).into());
        values.push(i64::from(offset).into());
        let items = self
            .connection
            .prepare(&format!(
                "SELECT {COLUMNS} FROM {TABLES} WHERE {filter}
                 ORDER BY j.listed_on DESC, j.id DESC LIMIT ? OFFSET ?"
            ))?
            .query_map(params_from_iter(&values), job_from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok((items, total))
    }

    /// The titles and levels of some postings, by id, after one of them. This is
    /// for working levels out again in small steps.
    pub fn levels_after(&self, id: i64, limit: u32) -> Result<Vec<(i64, String, Option<Level>)>> {
        Ok(self
            .connection
            .prepare("SELECT id, title, level FROM jobs WHERE id > ?1 ORDER BY id LIMIT ?2")?
            .query_map(params![id, limit], |row| {
                let level: Option<Code<Level>> = row.get(2)?;
                Ok((row.get(0)?, row.get(1)?, level.map(|code| code.0)))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Changes the levels of some postings.
    pub fn set_levels(&mut self, levels: &[(i64, Option<Level>)]) -> Result<()> {
        let transaction = self.write()?;
        for (id, level) in levels {
            transaction
                .prepare_cached("UPDATE jobs SET level = ?2 WHERE id = ?1")?
                .execute(params![id, level.map(Code)])?;
        }
        transaction.commit()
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

    /// The newest posting with exactly this link, or else the only one that the
    /// link leads to.
    pub fn job_by_url(&self, url: &str) -> Result<Option<Job>> {
        let exact = self
            .connection
            .query_row(
                &format!("SELECT {COLUMNS} FROM {TABLES} WHERE j.url = ?1 ORDER BY j.id DESC"),
                [url],
                job_from_row,
            )
            .optional()?;
        if exact.is_some() {
            return Ok(exact);
        }
        let (page, _) = link_parts(url);
        let near: Vec<(i64, String)> = self
            .connection
            .prepare("SELECT id, url FROM jobs WHERE substr(url, 1, length(?1)) = ?1")?
            .query_map([page], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut fitting = near.iter().filter(|(_, posting)| leads_to(url, posting));
        match (fitting.next(), fitting.next()) {
            (Some((id, _)), None) => self.job(*id),
            _ => Ok(None),
        }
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

    /// Reads every posting, to find out whether that works.
    pub(super) fn read_all_jobs(&self) -> Result<()> {
        self.connection
            .prepare(&format!("SELECT {COLUMNS} FROM {TABLES}"))?
            .query_map([], job_from_row)?
            .try_for_each(|job| job.map(drop))?;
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

/// The page a link opens, and the parts that follow its address.
fn link_parts(link: &str) -> (&str, impl Iterator<Item = &str>) {
    let end = link.find(['?', '#']).unwrap_or(link.len());
    let (page, rest) = link.split_at(end);
    let parts = rest.split(['?', '&', '#']).filter(|part| !part.is_empty());
    (page.trim_end_matches('/'), parts)
}

/// True when a link opens a posting. A shared link often has extra parts at its
/// end. What the posting's own link has there must be in it too, because some
/// boards put the job's id there.
fn leads_to(link: &str, posting: &str) -> bool {
    let (page, given) = link_parts(link);
    let (own_page, mut own) = link_parts(posting);
    let given: Vec<&str> = given.collect();
    page == own_page && own.all(|part| given.contains(&part))
}

/// Which part of a list by place.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlacePart {
    Sure,
    Unclear,
    Elsewhere,
}

/// Which postings of a list a part of it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LevelPart {
    Any,
    /// Those with one of the levels asked for.
    Stated,
    Unstated,
}

/// The `WHERE` part for a part of a query, and its values in order.
fn filter(
    query: &JobQuery,
    locations: Option<&[Whereabouts]>,
    level: LevelPart,
) -> Result<(String, Vec<Value>)> {
    let mut clauses = vec!["1".to_owned()];
    let mut values: Vec<Value> = Vec::new();
    match level {
        LevelPart::Any => {}
        LevelPart::Stated => one_of("j.level", &query.levels, &mut clauses, &mut values)?,
        LevelPart::Unstated => clauses.push("j.level IS NULL".into()),
    }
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
    if query.states_pay {
        clauses.push("j.pay IS NOT NULL".into());
    }
    if let Some(locations) = locations {
        // One JSON value, because SQLite limits how many values a query can have.
        clauses.push(
            "coalesce(j.workplace, '') || ' ' || j.location IN (SELECT value FROM json_each(?))"
                .into(),
        );
        let locations: Vec<String> = locations
            .iter()
            .map(|(location, workplace)| {
                let workplace = serde_json::to_value(workplace)
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()));
                Ok(format!(
                    "{} {location}",
                    workplace?.as_str().unwrap_or_default()
                ))
            })
            .collect::<rusqlite::Result<_>>()?;
        values.push(serde_json::json!(locations).to_string().into());
    }
    if !query.include_closed {
        clauses.push("j.closed_at IS NULL".into());
    }
    if !query.include_hidden {
        clauses.push("j.hidden = 0".into());
    }
    // Last, because SQLite goes from left to right, and this reads the long texts.
    // People write lists with commas, and mean the words.
    let text = query.text.to_lowercase();
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|word| !word.is_empty())
        .collect();
    if words.len() > MAX_WORDS {
        return Err(StoreError::Invalid(format!(
            "Search for at most {MAX_WORDS} words at a time."
        )));
    }
    for word in words {
        clauses.push("instr(j.search_text, ?) > 0".into());
        values.push(word.to_owned().into());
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

fn stored(transaction: &Write<'_>, posting: &Posting) -> Result<Option<Job>> {
    Ok(transaction
        .prepare_cached(&format!(
            "SELECT {COLUMNS} FROM {TABLES} WHERE j.source = ?1 AND j.external_id = ?2"
        ))?
        .query_row(params![posting.source, posting.external_id], job_from_row)
        .optional()?)
}

/// Stores postings. See [`Store::record_board`].
fn record(
    transaction: &Write<'_>,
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
    let mut outcome = BoardOutcome::default();
    let mut listed = HashSet::with_capacity(postings.len());
    for posting in postings {
        // Some boards list a posting twice. The first one counts.
        if !listed.insert(posting.external_id.as_str()) {
            continue;
        }
        match stored(transaction, posting)? {
            None => {
                insert(transaction, posting, now)?;
                outcome.added += 1;
            }
            Some(job) => {
                let mut posting = posting.clone();
                if posting.description.is_empty() {
                    // It was fetched on its own; see `set_description`.
                    posting.description.clone_from(&job.posting.description);
                }
                if job.closed_at.is_some() || job.posting != posting {
                    update(transaction, &job, &posting)?;
                    outcome.updated += 1;
                }
                transaction
                    .prepare_cached("UPDATE jobs SET last_listed = ?2 WHERE id = ?1")?
                    .execute(params![job.id, At(now)])?;
            }
        }
    }
    if complete {
        for (id, external_id) in open_postings(transaction, source)? {
            if !listed.contains(external_id.as_str()) {
                transaction.execute(
                    "UPDATE jobs SET closed_at = ?2 WHERE id = ?1",
                    params![id, At(now)],
                )?;
                outcome.closed += 1;
            }
        }
    }
    Ok(outcome)
}

fn insert(transaction: &Write<'_>, posting: &Posting, now: Timestamp) -> Result<()> {
    transaction
        .prepare_cached(
            "INSERT INTO jobs (source, external_id, company, title, url, location, workplace,
                 level, posted_on, description, search_text, listed_on, first_seen, last_listed,
                 pay)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13, ?14)",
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

fn update(transaction: &Write<'_>, job: &Job, posting: &Posting) -> Result<()> {
    transaction
        .prepare_cached(
            "UPDATE jobs SET company = ?2, title = ?3, url = ?4, location = ?5, workplace = ?6,
                 level = ?7, posted_on = ?8, description = ?9, search_text = ?10, listed_on = ?11,
                 pay = ?12, closed_at = NULL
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

fn open_postings(transaction: &Write<'_>, source: &str) -> Result<Vec<(i64, String)>> {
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
        described_at: row.get::<_, Option<At>>(16)?.map(|at| at.0),
    })
}
