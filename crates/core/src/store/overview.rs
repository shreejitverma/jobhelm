//! The search at a glance.

use std::collections::{HashMap, HashSet};

use jiff::{ToSpan, civil::Date};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Result, Store, applications,
    people::FollowUp,
    sql::{At, Code, local_day},
};
use crate::{Application, FoundThrough, Stage};

/// Days without news after which an open application counts as stale.
const STALE_AFTER_DAYS: i32 = 14;
/// Days after which an application without an interview counts as not leading to one.
const OUTCOME_AFTER_DAYS: i32 = 21;
/// Applications a way of finding jobs needs before its interviews are shown.
const ENOUGH: u32 = 10;
/// Weeks of history in [`Overview::weeks`], with the current one.
const WEEKS: i64 = 12;

/// The whole search in numbers, and what needs attention.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Overview {
    /// Applications in each stage now. Every stage is listed, in order.
    pub stages: Vec<StageCount>,
    /// How many applications ever got as far as each stage, or further. From
    /// saved to accepted, in order.
    pub funnel: Vec<StageCount>,
    /// How often applications lead to something.
    pub rates: Rates,
    /// Open applications whose next action is due today or overdue, oldest first.
    pub due: Vec<Application>,
    /// Applications with no news for two weeks and nothing planned, quietest first.
    pub stale: Vec<StaleApplication>,
    /// Applications sent in each of the last 12 weeks, oldest first.
    pub weeks: Vec<WeekCount>,
    /// Applications that came from a file in those weeks, already sent, without the
    /// day. They are in none of the weeks.
    pub undated: u32,
    /// Referrals the user asked for about a week ago.
    pub follow_ups: Vec<FollowUp>,
    /// Which ways of finding a job lead to interviews, as far as that is known.
    pub sources: SourceInsight,
}

/// What the user's own numbers say about ways of finding jobs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct SourceInsight {
    /// Each way that was used, most used first.
    pub counts: Vec<SourceCount>,
    /// What can be said about them.
    pub verdict: SourceVerdict,
    /// Applications with a way that do not count here. They came from a file as
    /// closed, and it did not say how far they got.
    pub left_out: u32,
}

/// How one way of finding jobs turned out.
///
/// Only applications with an outcome count: those that reached an interview,
/// were closed, or have waited three weeks. Newer ones would make a way look
/// worse than it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct SourceCount {
    /// The way.
    pub found_through: FoundThrough,
    /// Applications with an outcome.
    pub applications: u32,
    /// How many of them reached an interview. `None` while there are too few
    /// applications for that to mean anything.
    pub interviews: Option<u32>,
}

/// What the numbers allow to be said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum SourceVerdict {
    /// Fewer than two ways have enough applications to compare.
    NotEnough {
        /// How many applications a way needs.
        needed: u32,
    },
    /// The differences are small enough to be chance.
    NoClearDifference,
    /// One way leads to interviews more often than every other, by more than
    /// chance would explain.
    Clear {
        /// That way.
        best: FoundThrough,
    },
}

/// A stage and a number of applications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct StageCount {
    /// The stage.
    pub stage: Stage,
    /// How many applications.
    pub count: u32,
}

/// Shares of the applications that were sent, from 0 to 1. `None` before the first.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Rates {
    /// Got any answer, a rejection included. One that came from a file as
    /// withdrawn is left out, since the file did not say.
    pub response: Option<f64>,
    /// Reached an interview.
    pub interview: Option<f64>,
    /// Reached an offer.
    pub offer: Option<f64>,
    /// Applications left out of the interviews and offers above. They came from
    /// a file as closed, and it did not say how far they got.
    pub left_out: u32,
    /// Those of them that are left out of `response` too.
    pub response_left_out: u32,
}

/// An application that has gone quiet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct StaleApplication {
    /// The application.
    pub application: Application,
    /// Days since it was sent or last changed stage.
    pub quiet_days: u32,
}

/// Applications sent in one week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct WeekCount {
    /// The Monday it started on.
    #[ts(type = "string")]
    pub starts_on: Date,
    /// How many were sent.
    pub applied: u32,
}

/// An application with what its history says about it.
struct Track {
    application: Application,
    furthest: Stage,
    /// The day it was sent, if it was.
    sent_on: Option<Date>,
    /// It came from a file that does not say when it was sent, so `sent_on` is the
    /// day of the import.
    is_undated: bool,
    /// The day of its last sign of life.
    last_news: Date,
    /// It may have got further than `furthest`, but nothing says so.
    path_unknown: bool,
}

impl Store {
    /// Sums up the search as of `today`.
    pub fn overview(&self, today: Date) -> Result<Overview> {
        let tracks = self.tracks()?;
        let count = |fits: &dyn Fn(&Track) -> bool| -> u32 {
            tracks.iter().map(|track| u32::from(fits(track))).sum()
        };
        let reached = |stage: Stage| count(&|track| track.furthest as u8 >= stage as u8);
        let sent = reached(Stage::Applied);
        let share_of = |part: u32, all: u32| (all > 0).then(|| f64::from(part) / f64::from(all));
        let left_out = count(&|track| track.path_unknown);
        let known = sent - left_out;
        // It was withdrawn, and nothing says whether the employer had answered.
        let answer_unknown = count(&|track| {
            track.path_unknown
                && track.furthest == Stage::Applied
                && track.application.draft.stage == Stage::Withdrawn
        });

        let mut due: Vec<&Application> = tracks
            .iter()
            .map(|track| &track.application)
            .filter(|application| !application.draft.stage.is_closed())
            .filter(|application| {
                application
                    .draft
                    .next_action_on
                    .is_some_and(|on| on <= today)
            })
            .collect();
        due.sort_by_key(|application| (application.draft.next_action_on, application.id));

        let mut stale: Vec<StaleApplication> = tracks
            .iter()
            .filter_map(|track| {
                let quiet_days = quiet_days(track, today)?;
                Some(StaleApplication {
                    application: track.application.clone(),
                    quiet_days,
                })
            })
            .collect();
        stale.sort_by_key(|stale| (std::cmp::Reverse(stale.quiet_days), stale.application.id));

        Ok(Overview {
            stages: Stage::ALL
                .map(|stage| StageCount {
                    stage,
                    count: count(&|track| track.application.draft.stage == stage),
                })
                .to_vec(),
            funnel: [
                Stage::Saved,
                Stage::Applied,
                Stage::Assessment,
                Stage::Interview,
                Stage::Offer,
                Stage::Accepted,
            ]
            .map(|stage| StageCount {
                stage,
                count: reached(stage),
            })
            .to_vec(),
            rates: Rates {
                response: share_of(
                    count(&|track| {
                        track.furthest as u8 > Stage::Applied as u8
                            || track.application.draft.stage == Stage::Rejected
                    }),
                    sent - answer_unknown,
                ),
                interview: share_of(reached(Stage::Interview), known),
                offer: share_of(reached(Stage::Offer), known),
                left_out,
                response_left_out: answer_unknown,
            },
            due: due.into_iter().cloned().collect(),
            stale,
            undated: weeks(&tracks, today, true)
                .iter()
                .map(|week| week.applied)
                .sum(),
            weeks: weeks(&tracks, today, false),
            follow_ups: self.follow_ups(today)?,
            sources: sources(&tracks, today),
        })
    }

    fn tracks(&self) -> Result<Vec<Track>> {
        let heard = self.last_heard()?;
        let mut changes: HashMap<i64, Vec<Change>> = HashMap::new();
        let mut statement = self
            .connection
            .prepare("SELECT application_id, to_stage, at, by_email FROM history ORDER BY id")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            changes.entry(row.get(0)?).or_default().push(Change {
                to: row.get::<_, Code<_>>(1)?.0,
                on: local_day(row.get::<_, At>(2)?.0),
                by_email: row.get(3)?,
            });
        }
        let ids = |which: &str| -> Result<HashSet<i64>> {
            Ok(self
                .connection
                .prepare(&format!("SELECT id FROM applications WHERE {which}"))?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?)
        };
        let unknown = ids("path_unknown = 1")?;
        let imported = ids("import_id IS NOT NULL")?;
        Ok(applications::all(&self.connection)?
            .into_iter()
            .map(|application| {
                let changes = changes.remove(&application.id).unwrap_or_default();
                let is_unknown = unknown.contains(&application.id);
                let heard = heard.get(&application.id).copied();
                // One that was sent later, in JobHelm, has the day in its history.
                let is_undated = imported.contains(&application.id)
                    && application.draft.applied_on.is_none()
                    && changes
                        .first()
                        .is_some_and(|first| least_reached(first.to) != Stage::Saved);
                Track {
                    is_undated,
                    ..track(application, &changes, heard, is_unknown)
                }
            })
            .collect())
    }
}

/// A change of stage.
struct Change {
    to: Stage,
    on: Date,
    by_email: bool,
}

fn track(
    application: Application,
    changes: &[Change],
    heard: Option<Date>,
    is_unknown: bool,
) -> Track {
    let draft = &application.draft;
    let withdrawn_after_sending = draft.stage == Stage::Withdrawn && draft.applied_on.is_some();
    let furthest = changes
        .iter()
        .map(|change| least_reached(change.to))
        .chain(withdrawn_after_sending.then_some(Stage::Applied))
        .max_by_key(|stage| *stage as u8)
        .unwrap_or(Stage::Saved);
    let sent_on = (furthest != Stage::Saved)
        .then(|| {
            application.draft.applied_on.or_else(|| {
                let sent = |change: &&Change| least_reached(change.to) != Stage::Saved;
                changes.iter().find(sent).map(|change| change.on)
            })
        })
        .flatten();
    // The first entry only says when it was typed in, which can be long after it
    // was sent. A change by email happened when the email came, which `heard` has.
    let moved = changes.iter().skip(1).filter(|change| !change.by_email);
    let last_news = moved
        .map(|change| change.on)
        .chain(heard)
        .max()
        .unwrap_or_else(|| sent_on.unwrap_or_else(|| local_day(application.created_at)));
    Track {
        application,
        furthest,
        sent_on,
        is_undated: false,
        last_news,
        // Once it reached an interview here, or was never sent, nothing is open.
        path_unknown: is_unknown
            && (Stage::Applied as u8..Stage::Interview as u8).contains(&(furthest as u8)),
    }
}

/// How far an application must have come to be in this stage. A rejection
/// means it was sent; stepping away can happen before that, so there the date
/// it was sent decides.
const fn least_reached(stage: Stage) -> Stage {
    match stage {
        Stage::Rejected => Stage::Applied,
        Stage::Withdrawn => Stage::Saved,
        open => open,
    }
}

/// Days of silence, when they are too many and the user has nothing planned.
fn quiet_days(track: &Track, today: Date) -> Option<u32> {
    let draft = &track.application.draft;
    let waiting = matches!(
        draft.stage,
        Stage::Applied | Stage::Assessment | Stage::Interview
    );
    let planned = !draft.next_action.is_empty() || draft.next_action_on.is_some();
    if !waiting || planned {
        return None;
    }
    let days = (today - track.last_news).get_days();
    (days >= STALE_AFTER_DAYS)
        .then(|| u32::try_from(days).ok())
        .flatten()
}

/// Compares ways of finding jobs, and says no more than the numbers allow.
fn sources(tracks: &[Track], today: Date) -> SourceInsight {
    let mut counts = Vec::new();
    let mut ranges = Vec::new();
    let has_way = |track: &&Track| track.application.draft.found_through.is_some();
    let unknown = tracks.iter().filter(has_way);
    let left_out = unknown.map(|track| u32::from(track.path_unknown)).sum();
    for found_through in FoundThrough::ALL {
        let with_outcome = tracks.iter().filter(|track| {
            track.application.draft.found_through == Some(found_through)
                && !track.path_unknown
                && has_outcome(track, today)
        });
        let (mut applications, mut interviews) = (0, 0);
        for track in with_outcome {
            applications += 1;
            interviews += u32::from(track.furthest as u8 >= Stage::Interview as u8);
        }
        if applications == 0 {
            continue;
        }
        let enough = applications >= ENOUGH;
        if enough {
            ranges.push((found_through, likely_share(interviews, applications)));
        }
        counts.push(SourceCount {
            found_through,
            applications,
            interviews: enough.then_some(interviews),
        });
    }
    counts.sort_by_key(|count| std::cmp::Reverse(count.applications));
    let clear = ranges.iter().find(|(way, (lowest, _))| {
        ranges
            .iter()
            .filter(|(other, _)| other != way)
            .all(|(_, (_, highest))| lowest > highest)
    });
    SourceInsight {
        counts,
        left_out,
        verdict: match clear {
            _ if ranges.len() < 2 => SourceVerdict::NotEnough { needed: ENOUGH },
            Some((best, _)) => SourceVerdict::Clear { best: *best },
            None => SourceVerdict::NoClearDifference,
        },
    }
}

/// True when the application was sent and is no longer simply waiting.
fn has_outcome(track: &Track, today: Date) -> bool {
    track.sent_on.is_some_and(|sent_on| {
        track.furthest as u8 >= Stage::Interview as u8
            || track.application.draft.stage.is_closed()
            || (today - sent_on).get_days() >= OUTCOME_AFTER_DAYS
    })
}

/// The range that holds the true share 19 times out of 20 (Wilson's interval).
/// It is wide for small numbers, which is the point.
fn likely_share(part: u32, whole: u32) -> (f64, f64) {
    const Z: f64 = 1.96;
    let (part, whole) = (f64::from(part), f64::from(whole));
    let share = part / whole;
    let spread = Z * Z / whole;
    let middle = (share + spread / 2.0) / (1.0 + spread);
    let reach =
        Z * (share * (1.0 - share) / whole + spread / (4.0 * whole)).sqrt() / (1.0 + spread);
    (middle - reach, middle + reach)
}

/// Applications by the week they were sent in, or else came from a file without a day.
fn weeks(tracks: &[Track], today: Date, undated: bool) -> Vec<WeekCount> {
    let since_monday = i64::from(today.weekday().to_monday_zero_offset());
    (0..WEEKS)
        .rev()
        .filter_map(|back| {
            let starts_on = today.checked_sub((since_monday + 7 * back).days()).ok()?;
            let ends_on = starts_on.checked_add(6.days()).ok()?;
            let applied = tracks
                .iter()
                .filter(|track| track.is_undated == undated)
                .filter_map(|track| track.sent_on)
                .map(|on| u32::from((starts_on..=ends_on).contains(&on)))
                .sum();
            Some(WeekCount { starts_on, applied })
        })
        .collect()
}
