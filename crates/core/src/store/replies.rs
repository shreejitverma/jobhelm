//! Employer messages waiting for the user's decision.

use std::collections::HashMap;

use jiff::{Timestamp, civil::Date};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Result, Store, StoreError, applications,
    sql::{At, Code, local_day},
    write::Write,
};
use crate::{
    Application, ApplicationDraft, Reply, Stage, Suggestion,
    matching::{best_match, moves_forward},
};

/// What the user decided about a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "action", rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum Decision {
    /// Move this application to this stage. Its current stage is fine too, and
    /// then only the message is marked as dealt with.
    Approve {
        /// The application the message is about.
        #[ts(type = "number")]
        application_id: i64,
        /// Its new stage.
        stage: Stage,
    },
    /// Change nothing.
    Dismiss,
}

impl Store {
    /// Adds messages for the user to look at, and returns how many were new.
    /// A message that was added before is left as it is, decided or not.
    pub fn queue_replies(&mut self, replies: &[Reply], now: Timestamp) -> Result<usize> {
        let transaction = self.write()?;
        let mut added = 0;
        for reply in replies {
            added += transaction
                .prepare_cached(
                    "INSERT INTO replies (message_id, account, from_name, from_address, subject,
                         snippet, received_at, signal, queued_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                     ON CONFLICT (message_id) DO NOTHING",
                )?
                .execute(params![
                    reply.message_id,
                    reply.account,
                    reply.from_name,
                    reply.from_address,
                    reply.subject,
                    reply.snippet,
                    At(reply.received_at),
                    Code(reply.signal),
                    At(now),
                ])?;
        }
        transaction.commit()?;
        Ok(added)
    }

    /// Messages waiting for a decision, newest first.
    ///
    /// The application and the stage are worked out from the applications as
    /// they are now, so a suggestion never goes stale.
    pub fn suggestions(&self) -> Result<Vec<Suggestion>> {
        let applications = applications::all(&self.connection)?;
        Ok(self
            .connection
            .prepare(&format!(
                "{MESSAGES} WHERE decided_at IS NULL ORDER BY received_at DESC, id DESC"
            ))?
            .query_map([], |row| suggestion_from_row(row, &applications))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// The day of the newest message about each application, whether the user has
    /// dealt with it or not.
    pub(super) fn last_heard(&self) -> Result<HashMap<i64, Date>> {
        let mut heard: HashMap<i64, Date> = self
            .connection
            .prepare(
                "SELECT application_id, max(received_at) FROM replies
                 WHERE application_id IS NOT NULL GROUP BY application_id",
            )?
            .query_map([], |row| {
                Ok((row.get(0)?, local_day(row.get::<_, At>(1)?.0)))
            })?
            .collect::<rusqlite::Result<_>>()?;
        for waiting in self.suggestions()? {
            if let Some(id) = waiting.application_id {
                let day = local_day(waiting.reply.received_at);
                let last = heard.entry(id).or_insert(day);
                *last = day.max(*last);
            }
        }
        Ok(heard)
    }

    /// Carries out the user's decision, all or nothing.
    pub fn decide(&mut self, suggestion_id: i64, decision: Decision, now: Timestamp) -> Result<()> {
        let transaction = self.write()?;
        let message: Option<(At, Option<At>)> = transaction
            .query_row(
                "SELECT received_at, decided_at FROM replies WHERE id = ?1",
                [suggestion_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (received_at, decided_at) = message.ok_or(StoreError::NotFound("message"))?;
        if decided_at.is_some() {
            return Err(StoreError::Conflict(
                "You already dealt with this message.".into(),
            ));
        }
        // A message that matched and had nothing to propose was read and agreed
        // with, so it stays with its application. With a proposal, the match may
        // be what was wrong.
        let suggested = suggestion(&transaction, suggestion_id)?;
        let mut about = suggested
            .application_id
            .filter(|_| suggested.proposed_stage.is_none());
        if let Decision::Approve {
            application_id,
            stage,
        } = decision
        {
            about = Some(application_id);
            let before = applications::find(&transaction, application_id)?.draft;
            if before.stage != stage {
                if !moves_forward(before.stage, stage) {
                    return Err(StoreError::Conflict(
                        "This would move the application back. If that is right, change its stage \
                         on the application itself."
                            .into(),
                    ));
                }
                let from = before.stage;
                let mut draft = ApplicationDraft { stage, ..before };
                // An employer who writes has the application, so it was sent by then.
                let was_sent = from == Stage::Saved && stage != Stage::Withdrawn;
                if was_sent && draft.applied_on.is_none() {
                    draft.applied_on = Some(local_day(received_at.0));
                }
                applications::save(&transaction, application_id, &draft, now)?;
                applications::record_change(
                    &transaction,
                    application_id,
                    Some(from),
                    stage,
                    now,
                    true,
                )?;
            }
        }
        transaction.execute(
            "UPDATE replies SET decided_at = ?2, application_id = ?3 WHERE id = ?1",
            params![suggestion_id, At(now), about],
        )?;
        transaction.commit()?;
        Ok(())
    }
}

/// One message, with what it seems to be about.
fn suggestion(transaction: &Write<'_>, id: i64) -> Result<Suggestion> {
    let applications = applications::all(transaction)?;
    Ok(
        transaction.query_row(&format!("{MESSAGES} WHERE id = ?1"), [id], |row| {
            suggestion_from_row(row, &applications)
        })?,
    )
}

const MESSAGES: &str = "SELECT id, message_id, account, from_name, from_address, subject, snippet,
         received_at, signal
     FROM replies";

fn suggestion_from_row(
    row: &Row<'_>,
    applications: &[Application],
) -> rusqlite::Result<Suggestion> {
    let reply = Reply {
        message_id: row.get(1)?,
        account: row.get(2)?,
        from_name: row.get(3)?,
        from_address: row.get(4)?,
        subject: row.get(5)?,
        snippet: row.get(6)?,
        received_at: row.get::<_, At>(7)?.0,
        signal: row.get::<_, Code<_>>(8)?.0,
    };
    let application = best_match(&reply, applications);
    let proposed_stage = application.and_then(|application| {
        reply
            .signal
            .stage()
            .filter(|stage| moves_forward(application.draft.stage, *stage))
    });
    Ok(Suggestion {
        id: row.get(0)?,
        application_id: application.map(|application| application.id),
        proposed_stage,
        reply,
    })
}
