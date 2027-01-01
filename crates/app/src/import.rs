//! Applications from a spreadsheet or another tracker, as CSV.
//!
//! Nothing is stored before the user has seen what will happen. The preview
//! and the import read the file in the same way, so they cannot differ.
//! Whatever JobHelm does not understand goes into the notes or is shown as
//! skipped, with the reason. Nothing disappears quietly.

use std::collections::{BTreeMap, HashMap};

use jiff::{Timestamp, ToSpan, civil::Date};
use jobhelm_core::{ApplicationDraft, FoundThrough, ImportDone, Stage};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{App, Problem, export::found_through_name};

/// More rows than anyone's job search has.
const MAX_ROWS: usize = 5_000;
/// Cells shown for each column.
const SAMPLES: usize = 3;

/// What a column holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum ImportField {
    /// The employer.
    Company,
    /// The job title.
    Role,
    /// Where the application stands.
    Stage,
    /// The day it was sent.
    AppliedOn,
    /// A link to the job.
    Url,
    /// What to do next.
    NextAction,
    /// When to do it.
    NextActionOn,
    /// How the job was found.
    FoundThrough,
    /// Anything worth keeping. Several columns can be notes.
    Notes,
    /// Leave it out.
    Skip,
}

/// Which number comes first in a date such as 03/04/2026.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum DateOrder {
    /// The day, as in most of the world.
    DayFirst,
    /// The month, as in the United States.
    MonthFirst,
}

/// A file to bring in, and how to read it.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ImportRequest {
    /// The name of the file, to recognise the import later.
    pub file_name: String,
    /// The whole file.
    pub text: String,
    /// What each column holds, in order. Left out, JobHelm guesses.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub columns: Option<Vec<ImportField>>,
    /// What the file's own words for a stage mean.
    #[serde(default)]
    #[ts(optional, as = "Option<HashMap<String, Stage>>")]
    pub stages: HashMap<String, Stage>,
    /// Which number comes first in a date, when the file does not show it.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub date_order: Option<DateOrder>,
}

/// What an import would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ImportPreview {
    /// The columns of the file.
    pub columns: Vec<ImportColumn>,
    /// The words the file uses for stages.
    pub stage_words: Vec<StageWord>,
    /// How dates are read. `None` when it makes no difference.
    pub date_order: Option<DateOrder>,
    /// True when the file does not show which number comes first, so the user
    /// has to say.
    pub date_order_needed: bool,
    /// Each row, in the order of the file.
    pub rows: Vec<ImportRow>,
    /// Rows that would be added.
    pub to_add: u32,
    /// Rows that would be left out.
    pub to_skip: u32,
    /// What the user has to decide first. `None` when the import can start.
    pub blocked: Option<String>,
}

/// A column of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ImportColumn {
    /// Its name in the first row.
    pub name: String,
    /// Its first few values.
    pub samples: Vec<String>,
    /// What it holds.
    pub field: ImportField,
}

/// A word the file uses for a stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct StageWord {
    /// The word, as in the file.
    pub word: String,
    /// Rows that use it.
    pub count: u32,
    /// What it means. `None` when JobHelm cannot tell.
    pub stage: Option<Stage>,
}

/// A row of the file, as JobHelm reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ImportRow {
    /// Its line in the file.
    pub line: u32,
    /// The employer.
    pub company: String,
    /// The role.
    pub role: String,
    /// The stage. `None` while its word has no meaning.
    pub stage: Option<Stage>,
    /// The day it was sent.
    #[ts(type = "string | null")]
    pub applied_on: Option<Date>,
    /// Why it is left out, if it is.
    pub skipped: Option<String>,
    /// What to know about it, such as a date that could not be read.
    pub remarks: Vec<String>,
}

/// Says what an import would do, and changes nothing.
pub async fn preview(app: &App, request: ImportRequest) -> Result<ImportPreview, Problem> {
    Ok(plan(app, &request).await?.preview)
}

/// Adds the applications in a file.
pub async fn run(app: &App, request: ImportRequest) -> Result<ImportDone, Problem> {
    let plan = plan(app, &request).await?;
    if let Some(blocked) = plan.preview.blocked {
        return Err(Problem::invalid(blocked));
    }
    let drafts: Vec<ApplicationDraft> = plan.drafts.into_iter().flatten().collect();
    app.with_store(move |store| store.import(&request.file_name, &drafts, Timestamp::now()))
        .await
}

struct Plan {
    preview: ImportPreview,
    /// The application of each row that is not skipped.
    drafts: Vec<Option<ApplicationDraft>>,
}

async fn plan(app: &App, request: &ImportRequest) -> Result<Plan, Problem> {
    let (preview, drafts) = read(request)?;
    let complete: Vec<ApplicationDraft> = drafts.iter().flatten().cloned().collect();
    let duplicates = app
        .with_store(move |store| store.duplicates(&complete))
        .await?;
    let mut plan = Plan { preview, drafts };
    let mut duplicates = duplicates.into_iter();
    for (row, draft) in plan.preview.rows.iter_mut().zip(&mut plan.drafts) {
        if draft.is_some() && duplicates.next() == Some(true) {
            *draft = None;
            row.skipped = Some("You already have this application.".into());
        }
    }
    let count = |skipped: bool| {
        let rows = plan.preview.rows.iter();
        let count = rows.filter(|row| row.skipped.is_some() == skipped).count();
        u32::try_from(count).unwrap_or(u32::MAX)
    };
    (plan.preview.to_add, plan.preview.to_skip) = (count(false), count(true));
    if plan.preview.blocked.is_none() && plan.preview.to_add == 0 {
        plan.preview.blocked = Some("There is nothing new to add from this file.".into());
    }
    Ok(plan)
}

/// A row of cells and the line it is on.
type Row = (u32, Vec<String>);

fn read(
    request: &ImportRequest,
) -> Result<(ImportPreview, Vec<Option<ApplicationDraft>>), Problem> {
    let (names, rows) = table(&request.text)?;
    let fields = match &request.columns {
        Some(columns) if columns.len() == names.len() => columns.clone(),
        Some(_) => {
            return Err(Problem::invalid(
                "The columns do not fit this file. Choose the file again.",
            ));
        }
        None => guess_fields(&names),
    };
    for (field, what) in [
        (ImportField::Company, "company"),
        (ImportField::Role, "role"),
        (ImportField::Stage, "stage"),
        (ImportField::AppliedOn, "application date"),
        (ImportField::Url, "link"),
        (ImportField::NextAction, "next step"),
        (ImportField::NextActionOn, "next step's date"),
        (ImportField::FoundThrough, "way you found it"),
    ] {
        if fields.iter().filter(|given| **given == field).count() > 1 {
            return Err(Problem::invalid(format!(
                "Two columns are set as the {what}. Choose one, and set the other as notes."
            )));
        }
    }
    let dates = column(&rows, &fields, ImportField::AppliedOn).chain(column(
        &rows,
        &fields,
        ImportField::NextActionOn,
    ));
    let shown = date_order(dates);
    let date_order_needed = shown == Order::Unclear;
    let order = match shown {
        Order::Known(order) => Some(order),
        Order::Unclear => request.date_order,
        Order::NoMatter => None,
    };
    let stage_words = stage_words(&rows, &fields, &request.stages);
    let meaning: HashMap<String, Option<Stage>> = stage_words
        .iter()
        .map(|word| (fold(&word.word), word.stage))
        .collect();

    let (mut previews, mut drafts) = (Vec::new(), Vec::new());
    for (line, cells) in &rows {
        let (row, draft) = read_row(*line, cells, &names, &fields, &meaning, order);
        previews.push(row);
        drafts.push(draft);
    }
    let blocked = if !fields.contains(&ImportField::Company) {
        Some("Choose which column has the company.")
    } else if !fields.contains(&ImportField::Role) {
        Some("Choose which column has the role.")
    } else if stage_words.iter().any(|word| word.stage.is_none()) {
        Some("Say what each of your words for a stage means.")
    } else if date_order_needed && order.is_none() {
        Some("Say whether your dates start with the day or the month.")
    } else {
        None
    };
    let columns = names
        .into_iter()
        .zip(&fields)
        .enumerate()
        .map(|(index, (name, field))| ImportColumn {
            name,
            samples: rows
                .iter()
                .filter_map(|(_, cells)| cells.get(index))
                .filter(|cell| !cell.is_empty())
                .take(SAMPLES)
                .cloned()
                .collect(),
            field: *field,
        })
        .collect();
    let preview = ImportPreview {
        columns,
        stage_words,
        date_order: order,
        date_order_needed,
        rows: previews,
        to_add: 0,
        to_skip: 0,
        blocked: blocked.map(str::to_owned),
    };
    Ok((preview, drafts))
}

/// The column names and the rows that are not empty.
fn table(text: &str) -> Result<(Vec<String>, Vec<Row>), Problem> {
    // One kind of line end, so that lines are counted as an editor shows them.
    let text = text.trim_start_matches('\u{feff}');
    let text = &text.replace("\r\n", "\n").replace('\r', "\n");
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter(text))
        .from_reader(text.as_bytes());
    let mut names: Option<Vec<String>> = None;
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|_| {
            Problem::invalid(
                "JobHelm could not read this file. Save it as CSV from your spreadsheet, and try \
                 again.",
            )
        })?;
        let cells: Vec<String> = record.iter().map(clean).collect();
        if cells.iter().all(String::is_empty) {
            continue;
        }
        if names.is_none() {
            names = Some(cells);
            continue;
        }
        let line = record.position().map_or(0, csv::Position::line);
        rows.push((u32::try_from(line).unwrap_or(u32::MAX), cells));
        if rows.len() > MAX_ROWS {
            return Err(Problem::invalid(format!(
                "This file has more than {MAX_ROWS} rows. Split it into smaller files."
            )));
        }
    }
    let Some(mut names) = names.filter(|_| !rows.is_empty()) else {
        return Err(Problem::invalid(
            "This file has no applications in it. The first row must have the names of the \
             columns, and each row after it one application.",
        ));
    };
    let widest = rows.iter().map(|(_, cells)| cells.len()).max().unwrap_or(0);
    for number in names.len()..widest {
        names.push(format!("Column {}", number + 1));
    }
    for (index, name) in names.iter_mut().enumerate() {
        if name.is_empty() {
            *name = format!("Column {}", index + 1);
        }
    }
    Ok((names, rows))
}

/// A cell without stray spaces, and without the quote that JobHelm's own
/// export puts in front of text that looks like a formula.
fn clean(cell: &str) -> String {
    let cell = cell.trim();
    let text = match cell.strip_prefix('\'') {
        Some(rest) if rest.starts_with(['=', '+', '-', '@']) => rest,
        _ => cell,
    };
    text.to_owned()
}

/// What separates the cells: whatever splits the first row into most parts.
fn delimiter(text: &str) -> u8 {
    let first = text.lines().find(|line| !line.trim().is_empty());
    let count = |mark: u8| {
        let mut quoted = false;
        let bytes = first.unwrap_or_default().bytes();
        bytes
            .filter(|byte| {
                quoted ^= *byte == b'"';
                !quoted && *byte == mark
            })
            .count()
    };
    b",;\t|"
        .iter()
        .copied()
        .rev()
        .max_by_key(|mark| count(*mark))
        .unwrap_or(b',')
}

/// Lowercase words with single spaces.
fn fold(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Names that trackers and people give their columns.
const NAMES: &[(ImportField, &[&str])] = &[
    (
        ImportField::NextActionOn,
        &[
            "next action on",
            "next step on",
            "next step date",
            "next action date",
            "follow up date",
            "follow up on",
            "deadline",
            "due date",
            "due",
            "reminder",
        ],
    ),
    (
        ImportField::NextAction,
        &[
            "next action",
            "next step",
            "next steps",
            "follow up",
            "to do",
            "todo",
            "action",
        ],
    ),
    (
        ImportField::AppliedOn,
        &[
            "applied on",
            "date applied",
            "applied date",
            "application date",
            "date of application",
            "applied",
            "applied at",
            "date submitted",
            "submitted",
            "date sent",
            "date",
        ],
    ),
    (
        ImportField::Company,
        &[
            "company",
            "employer",
            "company name",
            "organisation",
            "organization",
            "employer name",
            "firm",
            "business",
        ],
    ),
    (
        ImportField::Role,
        &[
            "role",
            "job title",
            "title",
            "position",
            "job",
            "job role",
            "position title",
            "role title",
            "vacancy",
        ],
    ),
    (
        ImportField::Stage,
        &[
            "stage",
            "status",
            "application status",
            "state",
            "progress",
            "outcome",
            "result",
            "current status",
        ],
    ),
    (
        ImportField::Url,
        &[
            "link",
            "url",
            "job url",
            "job link",
            "posting",
            "job posting",
            "website",
            "link to job",
            "application link",
            "posting url",
        ],
    ),
    (
        ImportField::FoundThrough,
        &[
            "found through",
            "source",
            "found on",
            "found via",
            "how found",
            "how i found it",
            "where found",
            "channel",
            "via",
        ],
    ),
    // What JobHelm's own export adds for reading, and sets itself.
    (
        ImportField::Skip,
        &["added", "changed", "id", "created at", "updated at"],
    ),
];

/// The first column that fits a field gets it. A column nothing fits goes into
/// the notes.
fn guess_fields(names: &[String]) -> Vec<ImportField> {
    let mut taken = Vec::new();
    names
        .iter()
        .map(|name| {
            let name = fold(name);
            let fitting = NAMES
                .iter()
                .find(|(_, known)| known.contains(&name.as_str()))
                .map(|(field, _)| *field);
            match fitting {
                Some(field) if field == ImportField::Skip || !taken.contains(&field) => {
                    taken.push(field);
                    field
                }
                _ => ImportField::Notes,
            }
        })
        .collect()
}

/// The cells of the column with this field that are not empty.
fn column<'a>(
    rows: &'a [Row],
    fields: &[ImportField],
    field: ImportField,
) -> impl Iterator<Item = &'a str> {
    let index = fields.iter().position(|given| *given == field);
    rows.iter()
        .filter_map(move |(_, cells)| cells.get(index?))
        .map(String::as_str)
        .filter(|cell| !cell.is_empty())
}

fn stage_words(
    rows: &[Row],
    fields: &[ImportField],
    chosen: &HashMap<String, Stage>,
) -> Vec<StageWord> {
    let chosen: HashMap<String, Stage> = chosen
        .iter()
        .map(|(word, stage)| (fold(word), *stage))
        .collect();
    let mut words: BTreeMap<String, StageWord> = BTreeMap::new();
    for cell in column(rows, fields, ImportField::Stage) {
        let folded = fold(cell);
        let word = words.entry(folded).or_insert_with_key(|folded| StageWord {
            word: cell.to_owned(),
            count: 0,
            stage: chosen.get(folded).copied().or_else(|| guess_stage(folded)),
        });
        word.count += 1;
    }
    let mut words: Vec<StageWord> = words.into_values().collect();
    words.sort_by_key(|word| std::cmp::Reverse(word.count));
    words
}

/// What a word for a stage means. Words that could mean two things, such as
/// "declined" or "closed", are left for the user.
fn guess_stage(word: &str) -> Option<Stage> {
    const SIGNS: &[(Stage, &[&str])] = &[
        (
            Stage::Withdrawn,
            &[
                "withdr",
                "offer declined",
                "declined offer",
                "turned down offer",
                "i declined",
                "not interested",
            ],
        ),
        (
            Stage::Rejected,
            &[
                "reject",
                "unsuccessful",
                "not selected",
                "not moving forward",
                "turned down",
                "no longer considered",
            ],
        ),
        (Stage::Accepted, &["accepted", "hired", "signed"]),
        (Stage::Offer, &["offer"]),
        (
            Stage::Interview,
            &[
                "interview",
                "phone screen",
                "screening",
                "recruiter screen",
                "onsite",
                "on site",
                "final round",
                "second round",
                "first round",
            ],
        ),
        (
            Stage::Assessment,
            &[
                "assessment",
                "test",
                "take home",
                "coding challenge",
                "challenge",
                "assignment",
                "task",
            ],
        ),
        (
            Stage::Saved,
            &[
                "saved",
                "wishlist",
                "wish list",
                "bookmarked",
                "interested",
                "to apply",
                "not applied",
                "not yet applied",
                "planning",
                "draft",
                "want to apply",
                "shortlist",
            ],
        ),
        (
            Stage::Applied,
            &[
                "applied",
                "submitted",
                "sent",
                "awaiting",
                "waiting",
                "pending",
                "in review",
                "under review",
                "no response",
                "no reply",
                "received",
                "application complete",
            ],
        ),
    ];
    if word.is_empty() {
        return None;
    }
    let padded = format!(" {word}");
    SIGNS
        .iter()
        .find(|(_, signs)| {
            signs
                .iter()
                .any(|sign| padded.contains(&format!(" {sign}")))
        })
        .map(|(stage, _)| *stage)
}

fn guess_found_through(text: &str) -> Option<FoundThrough> {
    const SIGNS: &[(FoundThrough, &[&str])] = &[
        (
            FoundThrough::Referral,
            &[
                "referral",
                "referred",
                "friend",
                "colleague",
                "network",
                "contact",
                "word of mouth",
            ],
        ),
        (
            FoundThrough::Recruiter,
            &["recruiter", "agency", "headhunter", "recruitment"],
        ),
        (
            FoundThrough::Event,
            &["event", "fair", "meetup", "conference", "talk"],
        ),
        (
            FoundThrough::EmployerSite,
            &[
                "employer site",
                "company site",
                "company website",
                "employer website",
                "careers page",
                "career page",
                "careers site",
                "website",
                "direct",
                "their site",
            ],
        ),
        (
            FoundThrough::JobBoard,
            &[
                "job board",
                "linkedin",
                "indeed",
                "glassdoor",
                "ziprecruiter",
                "monster",
                "reed",
                "totaljobs",
                "handshake",
                "stepstone",
                "google jobs",
                "remotive",
                "jobicy",
                "arbeitnow",
                "wellfound",
                "dice",
            ],
        ),
        (FoundThrough::Other, &["other"]),
    ];
    let padded = format!(" {}", fold(text));
    SIGNS
        .iter()
        .find(|(_, signs)| {
            signs
                .iter()
                .any(|sign| padded.contains(&format!(" {sign}")))
        })
        .map(|(way, _)| *way)
}

fn read_row(
    line: u32,
    cells: &[String],
    names: &[String],
    fields: &[ImportField],
    meaning: &HashMap<String, Option<Stage>>,
    order: Option<DateOrder>,
) -> (ImportRow, Option<ApplicationDraft>) {
    let mut draft = ApplicationDraft {
        job_id: None,
        company: String::new(),
        role: String::new(),
        url: String::new(),
        stage: Stage::Saved,
        applied_on: None,
        next_action: String::new(),
        next_action_on: None,
        notes: String::new(),
        found_through: None,
        worked_there_before: false,
        cv_id: None,
    };
    let mut remarks = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut stage_cell = "";
    for ((cell, field), name) in cells.iter().zip(fields).zip(names) {
        if cell.is_empty() {
            continue;
        }
        // Kept in the notes when it cannot be understood, so nothing is lost.
        let mut keep = |remark: Option<String>| {
            remarks.extend(remark);
            notes.push(format!("{name}: {cell}"));
        };
        match field {
            ImportField::Company => draft.company.clone_from(cell),
            ImportField::Role => draft.role.clone_from(cell),
            ImportField::Stage => stage_cell = cell,
            ImportField::NextAction => draft.next_action.clone_from(cell),
            ImportField::Skip => {}
            ImportField::Notes if fold(name) == "notes" => notes.insert(0, cell.clone()),
            ImportField::Notes => keep(None),
            ImportField::AppliedOn | ImportField::NextActionOn => match parse_date(cell, order) {
                Some(date) if *field == ImportField::AppliedOn => draft.applied_on = Some(date),
                Some(date) => draft.next_action_on = Some(date),
                None => keep(Some(format!(
                    "The date \"{cell}\" could not be read. It goes into the notes."
                ))),
            },
            ImportField::Url => match web_link(cell) {
                Some(url) => draft.url = url,
                None => keep(Some(format!(
                    "\"{cell}\" is not a link. It goes into the notes."
                ))),
            },
            ImportField::FoundThrough => {
                draft.found_through = guess_found_through(cell);
                // "LinkedIn" says more than "job board", so the word is kept too.
                let says_it_all = draft
                    .found_through
                    .is_some_and(|way| fold(found_through_name(way)) == fold(cell));
                if !says_it_all {
                    keep(None);
                }
            }
        }
    }
    draft.notes = notes.join("\n");
    let stage = if stage_cell.is_empty() {
        Some(if draft.applied_on.is_some() {
            Stage::Applied
        } else {
            Stage::Saved
        })
    } else {
        meaning.get(&fold(stage_cell)).copied().flatten()
    };
    draft.stage = stage.unwrap_or(Stage::Saved);
    let skipped = match (draft.company.is_empty(), draft.role.is_empty()) {
        (true, true) => Some("It has no company and no role."),
        (true, false) => Some("It has no company."),
        (false, true) => Some("It has no role."),
        (false, false) => None,
    };
    let row = ImportRow {
        line,
        company: draft.company.clone(),
        role: draft.role.clone(),
        stage,
        applied_on: draft.applied_on,
        skipped: skipped.map(str::to_owned),
        remarks,
    };
    (row, skipped.is_none().then_some(draft))
}

/// The cell as a link. People often leave out the start of one.
fn web_link(cell: &str) -> Option<String> {
    let lower = cell.to_lowercase();
    if cell.contains(char::is_whitespace) {
        return None;
    }
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Some(cell.to_owned());
    }
    let host = lower.split(['/', '?', '#']).next().unwrap_or_default();
    let named = host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-'));
    named.then(|| format!("https://{cell}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Order {
    /// The file shows it, as 25/12/2026 does.
    Known(DateOrder),
    /// Some dates could be read both ways.
    Unclear,
    /// There is no date that it matters for.
    NoMatter,
}

fn date_order<'a>(dates: impl Iterator<Item = &'a str>) -> Order {
    let (mut day_first, mut month_first, mut unclear) = (false, false, false);
    for date in dates {
        let Some((first, second, _)) = numbers(date) else {
            continue;
        };
        match (first > 12, second > 12) {
            (true, false) => day_first = true,
            (false, true) => month_first = true,
            (false, false) if first != second => unclear = true,
            _ => {}
        }
    }
    match (day_first, month_first) {
        (true, false) => Order::Known(DateOrder::DayFirst),
        (false, true) => Order::Known(DateOrder::MonthFirst),
        // Dates written both ways in one file: the unclear ones need an answer.
        _ if unclear => Order::Unclear,
        _ => Order::NoMatter,
    }
}

/// The three numbers of a date such as 03/04/2026 or 3.4.26.
fn numbers(date: &str) -> Option<(i8, i8, i16)> {
    let day = date.split(' ').next()?;
    let mut parts = day.split(['/', '.', '-']);
    let (first, second, year) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || first.len() > 2 {
        return None;
    }
    let year: i16 = match year.len() {
        2 => 2000 + year.parse::<i16>().ok()?,
        4 => year.parse().ok()?,
        _ => return None,
    };
    Some((first.parse().ok()?, second.parse().ok()?, year))
}

fn parse_date(cell: &str, order: Option<DateOrder>) -> Option<Date> {
    // 2026-03-04, with or without a time after it.
    let day = cell
        .get(..10)
        .filter(|_| cell[10..].is_empty() || cell[10..].starts_with(['T', ' ']));
    if let Some(date) = day.and_then(|day| day.parse::<Date>().ok()) {
        return Some(date);
    }
    if let Some((first, second, year)) = numbers(cell) {
        let (day, month) = match (first > 12, second > 12, order) {
            (true, false, _) => (first, second),
            (false, true, _) => (second, first),
            _ if first == second => (first, second),
            (_, _, Some(DateOrder::DayFirst)) => (first, second),
            (_, _, Some(DateOrder::MonthFirst)) => (second, first),
            (_, _, None) => return None,
        };
        return Date::new(year, month, day).ok();
    }
    if let Ok(days) = cell.parse::<i32>() {
        // A spreadsheet's own number for a day, when it lost its format.
        return (30_000..80_000)
            .contains(&days)
            .then(|| {
                jiff::civil::date(1899, 12, 30)
                    .checked_add(days.days())
                    .ok()
            })
            .flatten();
    }
    named_date(cell)
}

/// "4 March 2026", "Mar 4, 2026", "Wed, 4 Mar 2026", "4-Mar-26".
fn named_date(cell: &str) -> Option<Date> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let folded = fold(cell);
    let (mut day, mut month, mut year) = (None, None, None);
    for word in folded.split(' ') {
        let digits: &str = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        if let Ok(number) = digits.parse::<i16>() {
            match digits.len() {
                4 => year = year.or(Some(number)),
                _ if day.is_none() => day = i8::try_from(number).ok(),
                2 if year.is_none() => year = Some(2000 + number),
                _ => {}
            }
        } else if let Some(start) = word.get(..3)
            && let Some(index) = MONTHS.iter().position(|name| *name == start)
        {
            month = month.or(i8::try_from(index + 1).ok());
        }
    }
    Date::new(year?, month?, day?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_read_in_the_ways_people_write_them() {
        let march = Some(jiff::civil::date(2026, 3, 4));
        for text in [
            "2026-03-04",
            "2026-03-04T09:30:00Z",
            "2026-03-04 09:30",
            "4 March 2026",
            "Mar 4, 2026",
            "Wed, 4 Mar 2026",
            "4th March 2026",
            "4-Mar-26",
            "46085",
        ] {
            assert_eq!(parse_date(text, None), march, "{text}");
        }
        assert_eq!(parse_date("04/03/2026", Some(DateOrder::DayFirst)), march);
        assert_eq!(parse_date("3/4/26", Some(DateOrder::MonthFirst)), march);
        assert_eq!(parse_date("04.03.2026", Some(DateOrder::DayFirst)), march);
        assert_eq!(parse_date("03/04/2026", None), None, "it could be either");
        for text in [
            "",
            "soon",
            "2026",
            "31/02/2026",
            "99/99/2026",
            "12",
            "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}",
        ] {
            assert_eq!(parse_date(text, Some(DateOrder::DayFirst)), None, "{text}");
        }
    }

    #[test]
    fn the_order_of_a_date_is_worked_out_from_the_whole_column() {
        let order = |dates: &[&str]| date_order(dates.iter().copied());
        assert_eq!(
            order(&["03/04/2026", "25/12/2026"]),
            Order::Known(DateOrder::DayFirst)
        );
        assert_eq!(
            order(&["03/04/2026", "12/25/2026"]),
            Order::Known(DateOrder::MonthFirst)
        );
        assert_eq!(order(&["03/04/2026"]), Order::Unclear);
        assert_eq!(
            order(&["25/12/2026", "12/25/2026", "03/04/2026"]),
            Order::Unclear
        );
        assert_eq!(
            order(&["05/05/2026", "2026-01-02", "soon"]),
            Order::NoMatter
        );
    }

    #[test]
    fn stage_words_are_understood_or_left_to_the_user() {
        for (word, stage) in [
            ("applied", Some(Stage::Applied)),
            ("application submitted", Some(Stage::Applied)),
            ("not applied", Some(Stage::Saved)),
            ("phone screen", Some(Stage::Interview)),
            ("offer declined", Some(Stage::Withdrawn)),
            ("offer accepted", Some(Stage::Accepted)),
            ("rejected after interview", Some(Stage::Rejected)),
            ("online test", Some(Stage::Assessment)),
            ("declined", None),
            ("closed", None),
            ("ghosted", None),
            ("latest", None),
        ] {
            assert_eq!(guess_stage(word), stage, "{word}");
        }
    }
}
