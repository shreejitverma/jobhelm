//! One module per source, each turning its documented answer into postings.

mod arbeitnow;
mod ashby;
mod greenhouse;
mod jobicy;
mod lever;
mod position;
mod recruitee;
mod remotive;
mod smartrecruiters;
mod teamtailor;
mod workable;

use std::collections::HashMap;

use jiff::{Timestamp, civil::Date, tz::TimeZone};
use jobhelm_core::{Posting, Workplace};
use serde::Deserialize;
use serde::de::{DeserializeOwned, Deserializer};
use serde_json::Value;
use url::Url;

use crate::fold::fold;
use crate::place::{REMOTE, says_remote};
use crate::{Board, BoardRead, Client, SourceError, level_of, text};

/// Longest id, name, and place kept, in characters. Anyone can publish a posting,
/// and what reads these looks at every word more than once.
const MAX_ID: usize = 300;
const MAX_NAME: usize = 300;
const MAX_LOCATION: usize = 2_000;

/// More pages than any real board has; a guard against a server that never ends.
const MAX_PAGES: usize = 200;

pub(crate) async fn read(
    client: &Client,
    board: &Board,
    company: Option<&str>,
) -> Result<BoardRead, SourceError> {
    let source = Source {
        client,
        board,
        company,
    };
    match board {
        Board::Greenhouse { slug } => greenhouse::read(&source, slug).await,
        Board::Lever { slug } => lever::read(&source, slug).await,
        Board::Ashby { slug } => ashby::read(&source, slug).await,
        Board::Workable { slug } => workable::read(&source, slug).await,
        Board::SmartRecruiters { slug } => smartrecruiters::read(&source, slug).await,
        Board::Recruitee { slug } => recruitee::read(&source, slug).await,
        Board::Teamtailor { slug } => teamtailor::read(&source, slug).await,
        Board::Remotive => remotive::read(&source).await,
        Board::Arbeitnow => arbeitnow::read(&source).await,
        Board::Jobicy => jobicy::read(&source).await,
    }
}

pub(crate) async fn description(
    client: &Client,
    board: &Board,
    external_id: &str,
) -> Result<Option<String>, SourceError> {
    match board {
        Board::SmartRecruiters { slug } => {
            let source = Source {
                client,
                board,
                company: None,
            };
            match smartrecruiters::description(&source, slug, external_id).await {
                // What is missing here is the job, not the board.
                Err(SourceError::NotFound { .. }) => Err(SourceError::JobClosed),
                text => text.map(Some),
            }
        }
        _ => Ok(None),
    }
}

/// The board being read, and how to ask it for a page.
struct Source<'a> {
    client: &'a Client,
    board: &'a Board,
    company: Option<&'a str>,
}

impl Source<'_> {
    /// Gets `https://host/path...?query` as JSON.
    async fn get<T: DeserializeOwned>(
        &self,
        host: &str,
        path: &[&str],
        query: &[(&str, &str)],
    ) -> Result<T, SourceError> {
        let body = self.bytes(host, path, query).await?;
        // The parser's message could quote the answer, so it is not passed on.
        serde_json::from_slice(&body).map_err(|_| unreadable(host))
    }

    /// Gets the body of `https://host/path...?query`.
    async fn bytes(
        &self,
        host: &str,
        path: &[&str],
        query: &[(&str, &str)],
    ) -> Result<Vec<u8>, SourceError> {
        let mut url = Url::parse(&format!("https://{host}/")).map_err(|_| unreadable(host))?;
        // Each part is percent-encoded, so a name cannot add a path or a query.
        url.path_segments_mut()
            .map_err(|()| unreadable(host))?
            .clear()
            .extend(path);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        self.client.get(self.board, url).await
    }

    /// The employer's name: what the user typed, else what the board says,
    /// else the name in its address made readable.
    fn company(&self, published: Option<&str>) -> String {
        let named = [self.company, published]
            .into_iter()
            .flatten()
            .map(text::one_line)
            .find(|name| !name.is_empty());
        named.unwrap_or_else(|| {
            let slug = self.board.slug().unwrap_or_default();
            slug.split(['-', '_', ' '])
                .filter(|word| !word.is_empty())
                .map(capitalized)
                .collect::<Vec<_>>()
                .join(" ")
        })
    }

    fn collector(&self) -> Collector<'_> {
        Collector {
            board: self.board,
            seen: HashMap::new(),
            postings: Vec::new(),
            unreadable: 0,
        }
    }
}

fn unreadable(host: &str) -> SourceError {
    SourceError::Format {
        host: host.to_owned(),
    }
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map_or_default(|first| first.to_uppercase().chain(chars).collect())
}

/// A posting as an adapter found it, before cleaning and checks.
#[derive(Default)]
struct Draft {
    external_id: String,
    company: String,
    title: String,
    url: String,
    location: String,
    workplace: Option<Workplace>,
    posted_on: Option<Date>,
    /// Plain text.
    description: String,
    /// In plain words; see the `pay` module.
    pay: Option<String>,
}

/// Gathers the postings of a board across its pages.
struct Collector<'a> {
    board: &'a Board,
    /// Where each posting is in `postings`, by its id.
    seen: HashMap<String, usize>,
    postings: Vec<Posting>,
    unreadable: usize,
}

impl Collector<'_> {
    /// Adds one page. `convert` returns `None` for a posting its employer chose
    /// not to list. One that cannot be read is counted, not dropped silently.
    fn add<T: DeserializeOwned>(
        &mut self,
        items: Vec<Value>,
        convert: impl Fn(T) -> Option<Draft>,
    ) {
        for item in items {
            match serde_json::from_value::<T>(item).map(&convert) {
                Ok(None) => {}
                Ok(Some(draft)) => self.push(draft),
                Err(_) => self.unreadable += 1,
            }
        }
    }

    fn push(&mut self, draft: Draft) {
        match self.posting(draft) {
            Some(posting) => match self.seen.get(&posting.external_id) {
                None => {
                    self.seen
                        .insert(posting.external_id.clone(), self.postings.len());
                    self.postings.push(posting);
                }
                // Workable repeats a job for every city it is in. Elsewhere this
                // is a posting that moved between pages during the read.
                Some(&first) => {
                    if let Some(first) = self.postings.get_mut(first) {
                        first.location =
                            join([Some(&*first.location), Some(&*posting.location)], "; ");
                    }
                }
            },
            None => self.unreadable += 1,
        }
    }

    fn posting(&self, draft: Draft) -> Option<Posting> {
        let line = |text: &str, longest: usize| {
            let text = text::one_line(text);
            text::start(&text, longest).trim_end().to_owned()
        };
        let title = line(&draft.title, MAX_NAME);
        let external_id = text::one_line(&draft.external_id);
        let is_id = !external_id.is_empty() && external_id.chars().count() <= MAX_ID;
        if title.is_empty() || !is_id {
            return None;
        }
        let location = line(&draft.location, MAX_LOCATION);
        Some(Posting {
            source: self.board.key(),
            external_id,
            company: line(&draft.company, MAX_NAME),
            url: https_link(&draft.url)?,
            workplace: draft.workplace.or_else(|| workplace_in(&location)),
            level: level_of(&title),
            posted_on: draft.posted_on,
            description: draft.description,
            pay: draft.pay,
            title,
            location,
        })
    }

    /// Postings seen so far, readable or not.
    fn count(&self) -> usize {
        self.seen.len() + self.unreadable
    }

    /// Ends the read. `every_page` says whether the whole board was read.
    fn finish(self, every_page: bool, host: &str) -> Result<BoardRead, SourceError> {
        let host = host.to_owned();
        if self.unreadable == 0 {
            let problem = (!every_page).then_some(SourceError::Shortened { host });
            return Ok(self.read(problem));
        }
        if self.postings.is_empty() {
            return Err(SourceError::Format { host });
        }
        let count = self.unreadable;
        Ok(self.read(Some(SourceError::SomeUnreadable { host, count })))
    }

    /// Ends a read that found nothing where that may be a mistake.
    fn nothing_listed(self, host: &str) -> BoardRead {
        self.read(Some(SourceError::NoJobsListed {
            host: host.to_owned(),
        }))
    }

    /// Keeps what was read when a later page fails, but not when nothing was.
    fn stopped(self, error: SourceError, host: &str) -> Result<BoardRead, SourceError> {
        if self.postings.is_empty() {
            return Err(error);
        }
        Ok(self.read(Some(match error {
            // The board is there: its first page was read.
            SourceError::NotFound { .. } => SourceError::Shortened {
                host: host.to_owned(),
            },
            error => error,
        })))
    }

    fn read(self, problem: Option<SourceError>) -> BoardRead {
        BoardRead {
            postings: self.postings,
            complete: problem.is_none() && !self.board.is_feed(),
            problem,
        }
    }
}

/// The link, when it is a plain `https` one. Old `http` links are upgraded.
fn https_link(link: &str) -> Option<String> {
    let mut url = Url::parse(link.trim()).ok()?;
    if url.scheme() == "http" && url.port().is_none() {
        url.set_scheme("https").ok()?;
    }
    let plain = url.scheme() == "https"
        && url.domain().is_some()
        && url.username().is_empty()
        && url.password().is_none();
    plain.then(|| url.into())
}

/// Where the work is done, when a location says so in words.
fn workplace_in(location: &str) -> Option<Workplace> {
    let is_remote = says_remote(location);
    let location = location.to_lowercase();
    let says = |word: &str| {
        location
            .split(|c: char| !c.is_alphanumeric())
            .any(|part| part == word)
    };
    let is_partly = says("partly")
        || says("partially")
        || fold(&location).contains("part remote")
        || some_days(&location);
    if says("hybrid") || is_remote && is_partly {
        Some(Workplace::Hybrid)
    } else if is_remote {
        Some(Workplace::Remote)
    } else if says("onsite") || location.contains("on-site") || location.contains("in-office") {
        Some(Workplace::OnSite)
    } else {
        None
    }
}

/// True when a number of days stands right next to a word for remote work, as in
/// "2 days remote", or when the location has days and an office. Other days are
/// about hours or travel: "Remote (4-day week)".
fn some_days(location: &str) -> bool {
    let divided = location.replace(" - ", ",");
    let mut has_days = false;
    for part in divided.split(|c: char| !c.is_alphanumeric() && !matches!(c, ' ' | '-')) {
        let part = format!(" {} ", fold(part));
        let part = part.replace(" a week ", " ").replace(" per week ", " ");
        for (at, days) in part
            .match_indices(" day ")
            .chain(part.match_indices(" days "))
        {
            let (before, after) = (&part[..at], &part[at + days.len()..]);
            if after.starts_with("week ") || after.starts_with("shift ") {
                continue;
            }
            has_days = true;
            let before_number = before.rsplit_once(' ').map_or("", |(before, _)| before);
            let is_next = REMOTE.iter().any(|remote| {
                after.starts_with(&format!("{remote} "))
                    || before_number.ends_with(&format!(" {remote}"))
            });
            if is_next {
                return true;
            }
        }
    }
    let words = format!(" {} ", fold(location));
    has_days
        && [" office ", " onsite ", " on site "]
            .iter()
            .any(|word| words.contains(word))
}

/// The non-empty parts, each once, joined.
fn join<'a>(parts: impl IntoIterator<Item = Option<&'a str>>, separator: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for part in parts.into_iter().flatten().map(str::trim) {
        if !part.is_empty() && !kept.contains(&part) {
            kept.push(part);
        }
    }
    kept.join(separator)
}

/// The day at the start of an ISO date or time, as its publisher wrote it.
fn day(text: Option<&str>) -> Option<Date> {
    text?.get(..10)?.parse().ok()
}

fn day_of(timestamp: Result<Timestamp, jiff::Error>) -> Option<Date> {
    timestamp
        .ok()
        .map(|at| at.to_zoned_datetime(TimeZone::UTC).date())
}

/// The id of a posting before it is read, to compare places in a list.
fn raw_id(posting: &Value) -> Option<String> {
    id(posting.get("id")?).ok()
}

/// Reads an id that is a number in some answers and text in others.
fn id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::String(text) => Ok(text),
        Value::Number(number) => Ok(number.to_string()),
        _ => Err(serde::de::Error::custom("expected an id")),
    }
}

#[cfg(test)]
mod tests;
