//! Jobs: listing them, opening one, and adding one the user found elsewhere.

use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use jiff::{SignedDuration, Timestamp};
use jobhelm_core::{
    Job, JobQuery, Level, Locations, Posting, Store, StoreError, Whereabouts, Workplace,
};
use jobhelm_sources::{
    LEVEL_RULE, Match, Place, SourceError, level_of, matches, place_of, wanted_of,
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{App, Kind, Problem, boards, live::sentence, state::short_code};

/// The source of jobs the user added as text.
pub const ADDED: &str = "added";

/// How long a description that was fetched on its own is good for.
const DESCRIPTION_LIFE: SignedDuration = SignedDuration::from_hours(7 * 24);
/// How long to leave a posting alone after asking for its description, unless
/// its service allows more.
const ASK_AGAIN: SignedDuration = SignedDuration::from_mins(1);

/// A stored job and what to say about where it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a remark of its own"
)]
pub struct ListedJob {
    /// The job.
    #[serde(flatten)]
    pub job: Job,
    /// The service it was read from, such as `Remotive`; empty when the user
    /// added it as text.
    pub service: String,
    /// True when it comes from a feed of other sites' jobs. Show the service's
    /// name next to a link to the posting: the feeds ask for that.
    pub from_feed: bool,
    /// The user added it as text, so no board keeps it up to date.
    pub added_by_user: bool,
    /// The place asked for may or may not be where this job is.
    pub location_unclear: bool,
    /// It looks like it is somewhere else than the place asked for.
    pub other_place: bool,
    /// Why the description could not be fetched. Only when one job is opened.
    pub description_error: Option<String>,
}

/// Jobs that fit a search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct JobList {
    /// The jobs on this page.
    pub items: Vec<ListedJob>,
    /// How many there are on all pages.
    pub total: u32,
    /// How many of them come after the others because their location is unclear.
    pub unclear: u32,
    /// When levels were asked for: how many jobs fit everything else, but do not
    /// state a level. They count in `total`, and are in the list after the
    /// others, only when `unstated` was among the levels asked for.
    pub unstated_level: u32,
    /// When a place was asked for: how many jobs fit everything else, but look like
    /// they are somewhere else. They count in `total`, and are at the end of the
    /// list, only when `elsewhere` was asked for.
    pub elsewhere: u32,
    /// The place asked for is not one JobHelm knows, so jobs everywhere are shown.
    pub place_unknown: bool,
}

/// A job the user found somewhere.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct NewJob {
    /// A link to it. Enough on its own when it is on a board JobHelm can read.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub url: Option<String>,
    /// Its description, as text.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub text: Option<String>,
    /// The job title. Needed with a text.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub title: Option<String>,
    /// The employer. Needed with a text.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub company: Option<String>,
    /// Where it is.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub location: Option<String>,
    /// Refuse when it is there already, instead of bringing it up to date. Undo
    /// uses this, so that it never replaces something newer.
    #[serde(default)]
    #[ts(optional, as = "Option<bool>")]
    pub must_be_new: bool,
    /// Replace the text of a job that is there. Without this, a job with another
    /// text or another place is a conflict, so that the user is asked first.
    #[serde(default)]
    #[ts(optional, as = "Option<bool>")]
    pub replace: bool,
    /// Keep the job that is there, and add this one next to it.
    #[serde(default)]
    #[ts(optional, as = "Option<bool>")]
    pub keep_both: bool,
}

/// What adding a job did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct AddedJob {
    /// The job.
    pub job: ListedJob,
    /// False when it was there already.
    pub is_new: bool,
    /// The board it is on, when the user could follow it and does not yet.
    pub can_follow: Option<String>,
}

/// The places that locations mean. Reading one takes a while, and many jobs
/// share one, so each is read once.
pub(crate) type Places = HashMap<String, Place>;

/// Jobs that fit the query, newest first, and that are in `place` or may be.
pub async fn list(app: &App, query: JobQuery, place: &str) -> Result<JobList, Problem> {
    let place = place.trim();
    let wanted = wanted_of(place);
    let place_unknown = !place.is_empty() && !wanted.is_known();
    if place.is_empty() || place_unknown {
        let page = app.with_store(move |store| store.jobs(&query)).await?;
        return Ok(JobList {
            items: page.items.into_iter().map(|job| listed(app, job)).collect(),
            total: page.total,
            unclear: 0,
            unstated_level: page.unstated_level,
            elsewhere: 0,
            place_unknown,
        });
    }
    let places = app.clone();
    let (page, fits) = app
        .with_store(move |store| {
            let mut known = places.places();
            let fits: HashMap<Whereabouts, Match> = store
                .locations()?
                .into_iter()
                .map(|(location, workplace)| {
                    let place = known
                        .entry(location.clone())
                        .or_insert_with_key(|location| place_of(location));
                    // Many boards have a field of its own for remote work. When the
                    // two disagree, what the field does not say is unclear.
                    let stated = workplace.map(|workplace| workplace == Workplace::Remote);
                    let fit = match stated {
                        Some(remote) if remote != place.remote => {
                            let mut as_stated = place.clone();
                            as_stated.remote = remote;
                            let fit = matches(&as_stated, &wanted);
                            if remote {
                                fit
                            } else {
                                fit.max(matches(place, &wanted).min(Match::Maybe))
                            }
                        }
                        _ => matches(place, &wanted),
                    };
                    ((location, workplace), fit)
                })
                .collect();
            drop(known);
            let having = |wanted: Match| {
                let fitting = fits.iter().filter(|(_, fit)| **fit == wanted);
                fitting
                    .map(|(whereabouts, _)| whereabouts.clone())
                    .collect::<Vec<Whereabouts>>()
            };
            let places = Locations {
                sure: having(Match::Yes),
                unclear: having(Match::Maybe),
                elsewhere: having(Match::No),
            };
            let query = JobQuery {
                locations: Some(places),
                ..query
            };
            Ok((store.jobs(&query)?, fits))
        })
        .await?;
    let items = page.items.into_iter().map(|job| {
        let whereabouts = (job.posting.location.clone(), job.posting.workplace);
        let fit = fits.get(&whereabouts);
        ListedJob {
            location_unclear: fit == Some(&Match::Maybe),
            other_place: fit == Some(&Match::No),
            ..listed(app, job)
        }
    });
    Ok(JobList {
        items: items.collect(),
        total: page.total,
        unclear: page.unclear,
        unstated_level: page.unstated_level,
        elsewhere: page.elsewhere,
        place_unknown: false,
    })
}

/// One job with its description, which some boards only give one at a time. It
/// is fetched when the job is opened, and again after a week. If that fails,
/// what is there stays, with the reason.
pub async fn open(app: &App, id: i64) -> Result<ListedJob, Problem> {
    let job = app
        .with_store(move |store| store.job(id)?.ok_or(StoreError::NotFound("job")))
        .await?;
    let now = Timestamp::now();
    let posting = &job.posting;
    let is_old = job
        .described_at
        .is_some_and(|at| now.duration_since(at) > DESCRIPTION_LIFE);
    // A closed posting is gone from its board. What was kept is all there is.
    let fetch = job.closed_at.is_none() && (posting.description.is_empty() || is_old);
    if !fetch || posting.source == ADDED {
        return Ok(listed(app, job));
    }
    let rules = app.services().board_rules(&posting.source);
    let pause = rules
        .and_then(|rules| SignedDuration::try_from(rules.min_interval).ok())
        .map_or(ASK_AGAIN, |interval| interval.min(ASK_AGAIN));
    let claimed = !boards::is_waiting(app, &posting.source).await?
        && app
            .with_store(move |store| store.claim_description(id, pause, now))
            .await?;
    if !claimed {
        let missing = posting.description.is_empty();
        return Ok(ListedJob {
            description_error: missing.then(|| {
                "JobHelm may not ask for this text again so soon. Try again a little later."
                    .to_owned()
            }),
            ..listed(app, job)
        });
    }
    let fetched = app
        .services()
        .description(&posting.source, &posting.external_id)
        .await;
    Ok(match fetched {
        Ok(Some(text)) if !text.trim().is_empty() => {
            let job = app
                .with_store(move |store| store.set_description(id, text.trim(), now))
                .await?;
            listed(app, job)
        }
        Ok(_) => listed(app, job),
        // Its page still answers, but the employer has closed it. That says
        // nothing about the board.
        Err(error @ SourceError::JobClosed) => {
            let job = app
                .with_store(move |store| store.close_job(id, now))
                .await?;
            let missing = job.posting.description.is_empty();
            ListedJob {
                description_error: missing.then(|| said(&error)),
                ..listed(app, job)
            }
        }
        Err(error) => {
            boards::keep_wait(app, &job.posting.source, &error).await?;
            ListedJob {
                description_error: Some(said(&error)),
                ..listed(app, job)
            }
        }
    })
}

/// Keeps a job the user found, so that it is still there when the posting is
/// gone. A link is read only when it is on a board JobHelm may read.
pub async fn add(app: &App, new: NewJob) -> Result<AddedJob, Problem> {
    let given = |field: &Option<String>| field.as_deref().unwrap_or_default().trim().to_owned();
    let (url, text) = (given(&new.url), given(&new.text));
    if !url.is_empty() && !is_web_link(&url) {
        return Err(Problem::invalid(
            "The link must start with https://. Copy it from the top of your browser.",
        ));
    }
    if !url.is_empty() {
        let mut known = stored(app, &url).await?;
        let is_new = known.is_none() && text.is_empty();
        if is_new {
            read_for(app, &url).await?;
            known = stored(app, &url).await?;
            if known.is_none() {
                return Err(needs_text(
                    "JobHelm could not find this job on the employer's page.",
                ));
            }
        }
        // One page can have many jobs. With a text, it is the same job only when
        // everything the user gave is in it already, so that nothing is dropped.
        let is_meant = |job: &Job| {
            let has = |theirs: &str, mine: &str| mine.is_empty() || same_name(theirs, mine);
            let posting = &job.posting;
            text.is_empty()
                || !new.must_be_new
                    && posting.source != ADDED
                    && has(&posting.description, &text)
                    && has(&posting.title, &given(&new.title))
                    && has(&posting.company, &given(&new.company))
                    && has(&posting.location, &given(&new.location))
        };
        if let Some(job) = known.filter(is_meant) {
            return keep(app, job, is_new, is_new || !text.is_empty()).await;
        }
    }
    let posting = {
        if text.is_empty() {
            return Err(Problem::invalid("Paste a link or the text of the job."));
        }
        let (title, company) = (given(&new.title), given(&new.company));
        if title.is_empty() || company.is_empty() {
            return Err(Problem::invalid("Add the job title and the employer."));
        }
        Posting {
            source: ADDED.into(),
            // The same title and employer are the same job, when the link or else
            // the text is the same too.
            external_id: if url.is_empty() {
                fingerprint(&[&title, &company, &text])
            } else {
                let name = format!("{}\n{}", plain(&title), plain(&company));
                format!("{url} {}", short_code(&name))
            },
            level: level_of(&title),
            company,
            title,
            url,
            location: given(&new.location),
            workplace: None,
            posted_on: None,
            description: text,
            pay: None,
        }
    };
    let choice = Choice {
        must_be_new: new.must_be_new,
        replace: new.replace,
        keep_both: new.keep_both,
    };
    let (job, is_new) = app
        .with_store(move |store| store.at_once(|store| add_text(store, posting, choice)))
        .await?;
    finish(app, job, is_new).await
}

/// What the user wants when a job is there already.
#[derive(Debug, Clone, Copy)]
struct Choice {
    must_be_new: bool,
    replace: bool,
    keep_both: bool,
}

/// Stores a job that came as text, without losing one that only looks the same:
/// an employer can have two openings with one title on one page.
fn add_text(
    store: &mut Store,
    mut posting: Posting,
    choice: Choice,
) -> Result<(Job, bool), StoreError> {
    let there = store.jobs_named(&posting.source, &posting.external_id)?;
    let elsewhere = |job: &Job| {
        let place = &job.posting.location;
        !place.is_empty() && !posting.location.is_empty() && !same_name(place, &posting.location)
    };
    let same = there
        .iter()
        .find(|job| !elsewhere(job) && same_name(&job.posting.description, &posting.description));
    // The one that a new text belongs to, if it belongs to any.
    let closest = there.iter().find(|job| !elsewhere(job)).or(there.first());
    match (same, closest) {
        (Some(_), _) if choice.must_be_new => {
            return Err(StoreError::Conflict(
                "This job was added again in the meantime, so nothing was changed.".into(),
            ));
        }
        (Some(job), _) => posting.external_id.clone_from(&job.posting.external_id),
        (None, None) => {}
        (None, Some(_)) if choice.keep_both || choice.must_be_new => {
            let name = posting.external_id.clone();
            let mut number = 2;
            while there
                .iter()
                .any(|job| job.posting.external_id == posting.external_id)
            {
                posting.external_id = format!("{name} {number}");
                number += 1;
            }
        }
        (None, Some(job)) if choice.replace => {
            posting.external_id.clone_from(&job.posting.external_id);
        }
        (None, Some(job)) => return Err(StoreError::Conflict(which_one(job))),
    }
    store.add_job(&posting, Timestamp::now())
}

/// Asks what to do about a job that is there with another text or place.
fn which_one(job: &Job) -> String {
    let Posting {
        title,
        company,
        location,
        ..
    } = &job.posting;
    let place = if location.is_empty() {
        String::new()
    } else {
        format!(" in {location}")
    };
    let applied = if job.application_id.is_some() {
        " You have an application for it, and its text is what you applied to."
    } else {
        ""
    };
    format!(
        "JobHelm has {title} at {company}{place} already, and what you add now is different.{applied} \
         Keep both if they are two jobs. Replace it if this is the same job."
    )
}

/// A name without what people write differently each time.
fn plain(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

fn same_name(one: &str, other: &str) -> bool {
    plain(one) == plain(other)
}

async fn stored(app: &App, url: &str) -> Result<Option<Job>, Problem> {
    let url = url.to_owned();
    app.with_store(move |store| store.job_by_url(&url)).await
}

/// Reads the board behind a link, if JobHelm may, so that the job is stored.
async fn read_for(app: &App, url: &str) -> Result<(), Problem> {
    let Some(key) = app.services().board_key(url) else {
        return Err(needs_text(&why_not_readable(url)));
    };
    let read = boards::read_for_job(app, key).await?;
    if read.too_soon_until.is_some() {
        return Err(needs_text(
            "JobHelm asked this employer for its jobs a short while ago, and does not have this one.",
        ));
    }
    match read.error {
        // Some of it was read, and the job may be there.
        Some(error) if stored(app, url).await?.is_none() => Err(needs_text(&error)),
        _ => Ok(()),
    }
}

/// Keeps a job from a board. When the board is not watched, its jobs are
/// closed, and this one opens if the employer still lists it. That `is_known`
/// when the board was read just now, or when the user pasted the job's text.
/// What the board left out of the text is fetched. `is_new` when it was not
/// stored before.
async fn keep(app: &App, mut job: Job, is_new: bool, is_known: bool) -> Result<AddedJob, Problem> {
    if !boards::is_set_aside(app, &job).await? {
        let id = job.id;
        if job.hidden {
            app.with_store(move |store| store.set_hidden(id, false))
                .await?;
            job.hidden = false;
        }
        return finish(app, job, is_new).await;
    }
    if !is_known {
        let listed = boards::is_still_listed(app, &job).await?;
        if !listed.map_err(|error| needs_text(&error))? {
            return finish(app, job, false).await;
        }
    }
    let id = job.id;
    app.with_store(move |store| store.open_job(id)).await?;
    let opened = open(app, id).await?;
    let is_new = opened.job.closed_at.is_none();
    Ok(AddedJob {
        job: opened,
        ..finish(app, job, is_new).await?
    })
}

async fn finish(app: &App, job: Job, is_new: bool) -> Result<AddedJob, Problem> {
    let source = job.posting.source.clone();
    let can_follow = source != ADDED
        && !boards::is_feed(app, &source)
        && !boards::is_watched(app, &source).await?;
    Ok(AddedJob {
        job: listed(app, job),
        is_new,
        can_follow: can_follow.then_some(source),
    })
}

/// The setting with the rule that stored levels were worked out with.
const RULE: &str = "level_rule";

/// Works out the levels of stored jobs again when the rule is newer than the one
/// they were read with. It takes small steps, so that nobody waits for it, and
/// takes no more of them once `stop` is set. The next start goes on then.
pub async fn renew_levels(app: &App, stop: &AtomicBool) -> Result<(), Problem> {
    const AT_ONCE: u32 = 200;
    const PAUSE: Duration = Duration::from_millis(20);
    let used: Option<u32> = app.with_store(|store| store.get(RULE)).await?;
    if used.is_some_and(|used| used >= LEVEL_RULE) {
        return Ok(());
    }
    let mut last = 0;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let titles = app
            .with_store(move |store| store.levels_after(last, AT_ONCE))
            .await?;
        let Some((id, ..)) = titles.last() else {
            break;
        };
        last = *id;
        let changed: Vec<(i64, Option<Level>)> = titles
            .into_iter()
            .map(|(id, title, level)| (id, level_of(&title), level))
            .filter(|(_, new, old)| new != old)
            .map(|(id, new, _)| (id, new))
            .collect();
        if !changed.is_empty() {
            app.with_store(move |store| store.set_levels(&changed))
                .await?;
        }
        tokio::time::sleep(PAUSE).await;
    }
    app.with_store(|store| store.put(RULE, &LEVEL_RULE)).await
}

/// Removes a job the user added as text. `based_on` is its `described_at` when
/// the user looked at it.
pub async fn remove(app: &App, id: i64, based_on: Option<Timestamp>) -> Result<(), Problem> {
    app.with_store(move |store| store.delete_job(id, ADDED, based_on))
        .await
}

fn is_web_link(url: &str) -> bool {
    let lower = url.to_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !url.contains(char::is_whitespace)
}

/// A name for a job that has no link.
fn fingerprint(parts: &[&str]) -> String {
    let joined = parts.join("\n");
    format!("text:{}:{}", short_code(&joined), joined.len())
}

fn listed(app: &App, job: Job) -> ListedJob {
    let source = &job.posting.source;
    let added_by_user = source == ADDED;
    let rules = app.services().board_rules(source);
    ListedJob {
        service: match rules {
            Some(rules) => rules.service.to_owned(),
            None if added_by_user => String::new(),
            None => source.clone(),
        },
        from_feed: rules.is_some_and(|rules| rules.is_feed),
        added_by_user,
        location_unclear: false,
        other_place: false,
        description_error: None,
        job,
    }
}

/// The services that JobHelm reads employers' boards on, by their own domain.
const SERVICES: &[(&str, &str)] = &[
    ("greenhouse.io", "Greenhouse"),
    ("lever.co", "Lever"),
    ("ashbyhq.com", "Ashby"),
    ("workable.com", "Workable"),
    ("smartrecruiters.com", "SmartRecruiters"),
    ("recruitee.com", "Recruitee"),
    ("teamtailor.com", "Teamtailor"),
];

/// Why a link that names no board cannot be read.
pub(crate) fn why_not_readable(url: &str) -> String {
    let lower = url.trim().to_lowercase();
    let rest = lower
        .split_once("://")
        .map_or(lower.as_str(), |(_, rest)| rest);
    let host = rest.split(['/', '?', '#', ':']).next().unwrap_or_default();
    let under = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    if under("linkedin.com") || host.contains("indeed.") || host.contains("glassdoor.") {
        "This site does not allow apps to read its jobs.".to_owned()
    } else if host.contains("myworkdayjobs.") || under("workday.com") || under("myworkday.com") {
        "JobHelm cannot read jobs on Workday yet.".to_owned()
    } else if host.contains("personio.") {
        "JobHelm cannot read jobs on Personio yet.".to_owned()
    } else if let Some((_, service)) = SERVICES.iter().find(|(domain, _)| under(domain)) {
        format!(
            "This link opens the {service} site itself and does not name an employer. Open one of \
             the employer's jobs, and copy the link from there."
        )
    } else if !host.contains('.') {
        "This is not a link. Copy the whole link from the top of your browser.".to_owned()
    } else {
        "JobHelm cannot read this site. It can read employers' job pages on Greenhouse, Lever, \
         Ashby, Workable, SmartRecruiters, Recruitee, and Teamtailor."
            .to_owned()
    }
}

/// Asks for the text of a job, with the reason why the link is not enough.
pub(crate) fn needs_text(reason: &str) -> Problem {
    Problem::new(
        Kind::NeedsText,
        format!("{reason} Copy the text of the job and paste it here, and JobHelm will keep it."),
    )
}

/// The problem with a board, as a sentence of its own.
pub(crate) fn said(error: &jobhelm_sources::SourceError) -> String {
    sentence(&error.to_string())
}

/// Fails when what is stored about jobs is not what this module writes.
pub(crate) fn check_settings(store: &Store) -> Result<(), StoreError> {
    store.get::<u32>(RULE)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_that_cannot_be_read_are_named() {
        for (url, word) in [
            ("https://www.linkedin.com/jobs/view/1", "does not allow"),
            ("https://uk.indeed.com/viewjob?jk=1", "does not allow"),
            ("https://acme.wd5.myworkdayjobs.com/en-US/x", "Workday"),
            ("https://acme.jobs.personio.de/job/1", "Personio"),
            (
                "https://jobs.smartrecruiters.com/sr-jobs/search",
                "the SmartRecruiters site itself",
            ),
            (
                "https://jobs.workable.com/view/123/nurse-at-acme",
                "the Workable site itself",
            ),
            ("https://www.lever.co", "the Lever site itself"),
            ("https://acme.example/linkedin.com", "cannot read this site"),
            ("acme", "not a link"),
        ] {
            assert!(why_not_readable(url).contains(word), "{url}");
        }
    }

    #[test]
    fn a_fingerprint_depends_on_every_part() {
        let one = fingerprint(&["Nurse", "Acme", "Care"]);
        assert_eq!(one, fingerprint(&["Nurse", "Acme", "Care"]));
        assert_ne!(one, fingerprint(&["Nurse", "Acme", "Cara"]));
    }
}
