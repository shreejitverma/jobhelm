//! The job search, as data.

use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Where an application stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum Stage {
    /// Worth a look; not applied to yet.
    Saved,
    /// Submitted.
    Applied,
    /// A test, take-home task, or online assessment.
    Assessment,
    /// Any conversation, from a phone screen to a final round.
    Interview,
    /// An offer was made.
    Offer,
    /// The offer was accepted.
    Accepted,
    /// The employer said no.
    Rejected,
    /// The applicant stepped away.
    Withdrawn,
}

impl Stage {
    /// Every stage, in the order a search moves through them.
    pub const ALL: [Self; 8] = [
        Self::Saved,
        Self::Applied,
        Self::Assessment,
        Self::Interview,
        Self::Offer,
        Self::Accepted,
        Self::Rejected,
        Self::Withdrawn,
    ];

    /// True when nothing more will happen.
    #[must_use]
    pub const fn is_closed(self) -> bool {
        matches!(self, Self::Accepted | Self::Rejected | Self::Withdrawn)
    }
}

/// How senior a role is, when its title says so in so many words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum Level {
    /// Internships.
    Intern,
    /// Juniors, trainees, apprentices, and graduate programmes.
    Entry,
    /// No title says this. Only jobs that an older version stored have it.
    Mid,
    /// Senior roles.
    Senior,
    /// Heads, directors, vice presidents, and chief officers.
    Lead,
}

/// Where the work is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum Workplace {
    /// At the employer's site.
    OnSite,
    /// Some days on site.
    Hybrid,
    /// Anywhere the employer allows.
    Remote,
}

/// One posting as a source published it. `(source, external_id)` identifies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Posting {
    /// Board key, such as `greenhouse:acme` or `remotive`.
    pub source: String,
    /// The source's own id for the posting.
    pub external_id: String,
    /// Employer name, as people write it.
    pub company: String,
    /// Role title.
    pub title: String,
    /// Link to the posting; always `https`.
    pub url: String,
    /// Location text as published; empty when unknown.
    pub location: String,
    /// Where the work is done, when the source says.
    pub workplace: Option<Workplace>,
    /// Seniority, judged from the title.
    pub level: Option<Level>,
    /// Publication date, when the source says.
    #[ts(type = "string | null")]
    pub posted_on: Option<Date>,
    /// Plain-text description; empty when the source omits it.
    pub description: String,
    /// Pay as the source publishes it in its own field, such as
    /// `USD 80,000 to 100,000 a year`. Never converted or estimated. `None` when it
    /// publishes none there, though the description may name it.
    pub pay: Option<String>,
}

/// A stored posting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Job {
    /// Local id.
    #[ts(type = "number")]
    pub id: i64,
    /// What the source published.
    #[serde(flatten)]
    pub posting: Posting,
    /// When JobHelm first saw it.
    #[ts(type = "string")]
    pub first_seen: Timestamp,
    /// When a complete read of its board no longer listed it.
    #[ts(type = "string | null")]
    pub closed_at: Option<Timestamp>,
    /// Hidden by the user.
    pub hidden: bool,
    /// When the description was fetched on its own, for boards whose list
    /// leaves it out, or given by the user.
    #[ts(type = "string | null")]
    pub described_at: Option<Timestamp>,
    /// The application made for it, if any.
    #[ts(type = "number | null")]
    pub application_id: Option<i64>,
}

/// How the user came across a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum FoundThrough {
    /// The employer's own site.
    EmployerSite,
    /// A site that lists jobs of many employers.
    JobBoard,
    /// Someone who works there, or knows someone who does.
    Referral,
    /// A recruiter or agency.
    Recruiter,
    /// A fair, a talk, or another event.
    Event,
    /// Anything else.
    Other,
}

impl FoundThrough {
    /// Every way, in the order to offer them.
    pub const ALL: [Self; 6] = [
        Self::EmployerSite,
        Self::JobBoard,
        Self::Referral,
        Self::Recruiter,
        Self::Event,
        Self::Other,
    ];
}

/// Fields of an application the user can set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ApplicationDraft {
    /// The posting it came from, if it is in the store.
    #[ts(type = "number | null")]
    pub job_id: Option<i64>,
    /// Employer name.
    pub company: String,
    /// Role title.
    pub role: String,
    /// Link to the posting; empty when there is none.
    pub url: String,
    /// Current stage.
    pub stage: Stage,
    /// When it was submitted.
    #[ts(type = "string | null")]
    pub applied_on: Option<Date>,
    /// What to do next; empty when nothing is planned.
    pub next_action: String,
    /// When to do it.
    #[ts(type = "string | null")]
    pub next_action_on: Option<Date>,
    /// Free text.
    pub notes: String,
    /// How the user came across it, when they said.
    pub found_through: Option<FoundThrough>,
    /// The user worked for this employer before.
    pub worked_there_before: bool,
    /// The CV that was sent, when it is one of the saved ones.
    #[ts(type = "number | null")]
    pub cv_id: Option<i64>,
}

/// A tracked application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Application {
    /// Local id.
    #[ts(type = "number")]
    pub id: i64,
    /// What the user recorded.
    #[serde(flatten)]
    pub draft: ApplicationDraft,
    /// The name of the CV that was sent. It stays when that CV is removed.
    pub cv_name: Option<String>,
    /// When it was added.
    #[ts(type = "string")]
    pub created_at: Timestamp,
    /// When anything about it last changed.
    #[ts(type = "string")]
    pub updated_at: Timestamp,
}

/// A change to an application, and the version it was made from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ApplicationUpdate {
    /// Everything the user can set, as it should be now.
    #[serde(flatten)]
    pub draft: ApplicationDraft,
    /// The `updated_at` of the application the user was looking at.
    #[ts(type = "string")]
    pub updated_at: Timestamp,
    /// For an Undo: the `updated_at` that the undone change gave. A change of
    /// stage made then did not happen, so it leaves the history.
    #[serde(default)]
    #[ts(optional, type = "string | null")]
    pub undoes: Option<Timestamp>,
}

/// One change of stage. The first has no `from`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct StageChange {
    /// The stage before.
    pub from: Option<Stage>,
    /// The stage after.
    pub to: Stage,
    /// When it changed.
    #[ts(type = "string")]
    pub at: Timestamp,
    /// True when an approved email suggestion caused it.
    pub by_email: bool,
}

/// What an employer's message appears to say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum Signal {
    /// The application arrived.
    Received,
    /// A test or task was sent.
    Assessment,
    /// An interview is proposed or confirmed.
    Interview,
    /// An offer.
    Offer,
    /// A rejection.
    Rejection,
    /// About an application, but not clearly any of the above.
    Other,
}

impl Signal {
    /// The stage this message suggests, if any.
    #[must_use]
    pub const fn stage(self) -> Option<Stage> {
        match self {
            Self::Received => Some(Stage::Applied),
            Self::Assessment => Some(Stage::Assessment),
            Self::Interview => Some(Stage::Interview),
            Self::Offer => Some(Stage::Offer),
            Self::Rejection => Some(Stage::Rejected),
            Self::Other => None,
        }
    }
}

/// An employer message read from the user's mailbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Reply {
    /// `Message-ID`, or a stable substitute when it is missing.
    pub message_id: String,
    /// The mailbox it was read from.
    pub account: String,
    /// Sender's display name; may be empty.
    pub from_name: String,
    /// Sender's address.
    pub from_address: String,
    /// Subject, with control characters removed.
    pub subject: String,
    /// The start of the text, with control characters removed.
    pub snippet: String,
    /// When it arrived.
    #[ts(type = "string")]
    pub received_at: Timestamp,
    /// What it appears to say.
    pub signal: Signal,
}

/// A reply waiting for the user's decision. Nothing changes until they approve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Suggestion {
    /// Local id.
    #[ts(type = "number")]
    pub id: i64,
    /// The message.
    pub reply: Reply,
    /// The application it seems to be about.
    #[ts(type = "number | null")]
    pub application_id: Option<i64>,
    /// The change proposed, when it would move that application.
    pub proposed_stage: Option<Stage>,
}
