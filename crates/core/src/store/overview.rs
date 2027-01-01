//! The search at a glance.

use std::collections::HashMap;

use jiff::{ToSpan, civil::Date};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Result, Store, applications,
    sql::{At, Code, local_day},
};
use crate::{Application, Stage};

/// Days without news after which an open application counts as stale.
const STALE_AFTER_DAYS: i32 = 14;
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
    /// Got any answer, a rejection included.
    pub response: Option<f64>,
    /// Reached an interview.
    pub interview: Option<f64>,
    /// Reached an offer.
    pub offer: Option<f64>,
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
    /// The day of its last sign of life.
    last_news: Date,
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
        let share = |part: u32| (sent > 0).then(|| f64::from(part) / f64::from(sent));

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
                response: share(count(&|track| {
                    track.furthest as u8 > Stage::Applied as u8
                        || track.application.draft.stage == Stage::Rejected
                })),
                interview: share(reached(Stage::Interview)),
                offer: share(reached(Stage::Offer)),
            },
            due: due.into_iter().cloned().collect(),
            stale,
            weeks: weeks(&tracks, today),
        })
    }

    fn tracks(&self) -> Result<Vec<Track>> {
        let mut changes: HashMap<i64, Vec<(Stage, Date)>> = HashMap::new();
        let mut statement = self
            .connection
            .prepare("SELECT application_id, to_stage, at FROM history ORDER BY id")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let at = local_day(row.get::<_, At>(2)?.0);
            changes
                .entry(row.get(0)?)
                .or_default()
                .push((row.get::<_, Code<_>>(1)?.0, at));
        }
        Ok(applications::all(&self.connection)?
            .into_iter()
            .map(|application| {
                let changes = changes.remove(&application.id).unwrap_or_default();
                track(application, &changes)
            })
            .collect())
    }
}

fn track(application: Application, changes: &[(Stage, Date)]) -> Track {
    let draft = &application.draft;
    let withdrawn_after_sending = draft.stage == Stage::Withdrawn && draft.applied_on.is_some();
    let furthest = changes
        .iter()
        .map(|(stage, _)| least_reached(*stage))
        .chain(withdrawn_after_sending.then_some(Stage::Applied))
        .max_by_key(|stage| *stage as u8)
        .unwrap_or(Stage::Saved);
    let sent_on = (furthest != Stage::Saved)
        .then(|| {
            application.draft.applied_on.or_else(|| {
                changes
                    .iter()
                    .find(|(stage, _)| least_reached(*stage) != Stage::Saved)
                    .map(|(_, on)| *on)
            })
        })
        .flatten();
    // The first entry only says when it was typed in, which can be long after
    // it was sent.
    let last_news = match changes {
        [_, .., (_, on)] => *on,
        _ => sent_on.unwrap_or_else(|| local_day(application.created_at)),
    };
    Track {
        application,
        furthest,
        sent_on,
        last_news,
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

fn weeks(tracks: &[Track], today: Date) -> Vec<WeekCount> {
    let since_monday = i64::from(today.weekday().to_monday_zero_offset());
    (0..WEEKS)
        .rev()
        .filter_map(|back| {
            let starts_on = today.checked_sub((since_monday + 7 * back).days()).ok()?;
            let ends_on = starts_on.checked_add(6.days()).ok()?;
            let applied = tracks
                .iter()
                .filter_map(|track| track.sent_on)
                .map(|on| u32::from((starts_on..=ends_on).contains(&on)))
                .sum();
            Some(WeekCount { starts_on, applied })
        })
        .collect()
}
