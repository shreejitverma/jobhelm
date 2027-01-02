//! Applications from a spreadsheet or another tracker, as CSV.
//!
//! Nothing is stored before the user has seen what will happen. The preview
//! and the import read the file in the same way, so they cannot differ.
//!
//! One rule holds for every cell of a row that is added: it is stored in full in
//! its field, or it is kept word for word in the notes. Only a column that the
//! user leaves out is left out. Rows that are not added are shown, with the reason.

use std::{
    collections::{BTreeMap, HashMap},
    sync::LazyLock,
};

use jiff::{Timestamp, ToSpan, ZonedDateTime, civil::Date};
use jobhelm_core::{
    ApplicationDraft, Duplicate, FoundThrough, ImportDone, Imported, Stage, Store, StoreError,
};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    App, Problem,
    export::{HEADER, as_written, found_through_name, stage_name},
    state::blocking,
};

/// More rows than anyone's job search has.
const MAX_ROWS: usize = 5_000;
/// More columns than any tracker has.
const MAX_COLUMNS: usize = 200;
/// The longest name of a column, in letters. It is repeated in the notes of every row.
const MAX_NAME: usize = 200;
/// The most text that all notes together can hold, in bytes.
const MAX_NOTES: usize = 16 * 1024 * 1024;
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
    /// Whether the first row has the names of the columns. Left out, JobHelm
    /// looks for names it knows.
    #[serde(default)]
    #[ts(optional = nullable)]
    pub has_names: Option<bool>,
    /// Lines to add although they look like an application that is there.
    #[serde(default)]
    #[ts(optional, as = "Option<Vec<u32>>")]
    pub add_anyway: Vec<u32>,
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
    /// True when the first row has no name for the company or the role that
    /// JobHelm knows, so the user has to say whether it has names at all.
    pub names_needed: bool,
    /// Whether the first row is read as names.
    pub has_names: bool,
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
    /// Its name in the first row, or its number.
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
    /// The link to the job.
    pub url: String,
    /// How the job was found. `None` when the file does not say, or not clearly.
    pub found_through: Option<FoundThrough>,
    /// What to do next, and when.
    pub next_action: String,
    /// When to do it.
    #[ts(type = "string | null")]
    pub next_action_on: Option<Date>,
    /// Its notes, with everything that has no field of its own.
    pub notes: String,
    /// Why it is left out, if it is.
    pub skipped: Option<String>,
    /// It is left out because it looks like a copy, and can be added anyway.
    pub is_copy: bool,
    /// What to know about it, such as a date that could not be read.
    pub remarks: Vec<String>,
}

/// Says what an import would do, and changes nothing.
pub async fn preview(app: &App, request: ImportRequest) -> Result<ImportPreview, Problem> {
    Ok(plan(app, request).await?.preview)
}

/// Adds the applications in a file.
pub async fn run(app: &App, request: ImportRequest) -> Result<ImportDone, Problem> {
    let file_name = request.file_name.clone();
    let plan = plan(app, request).await?;
    if let Some(blocked) = plan.preview.blocked {
        return Err(Problem::invalid(blocked));
    }
    let items: Vec<Imported> = plan.items.into_iter().flatten().collect();
    app.with_store(move |store| store.import(&file_name, &items, Timestamp::now()))
        .await
}

struct Plan {
    preview: ImportPreview,
    /// The application of each row that is not skipped.
    items: Vec<Option<Imported>>,
}

async fn plan(app: &App, request: ImportRequest) -> Result<Plan, Problem> {
    // A large file takes a while, and other requests must not wait for it.
    let today = ZonedDateTime::now().date();
    let (preview, items) = blocking(move || read(&request, today)).await??;
    app.with_store(move |store| settle(store, preview, items))
        .await
}

/// Leaves out what looks like a copy, unless the user wants it, and counts.
fn settle(
    store: &Store,
    mut preview: ImportPreview,
    mut items: Vec<Option<Imported>>,
) -> Result<Plan, StoreError> {
    let complete: Vec<&Imported> = items.iter().flatten().collect();
    let mut duplicates = store.duplicates(&complete)?.into_iter();
    let lines: Vec<u32> = preview
        .rows
        .iter()
        .filter(|row| row.skipped.is_none())
        .map(|row| row.line)
        .collect();
    for (row, item) in preview.rows.iter_mut().zip(&mut items) {
        let Some(imported) = item else {
            continue;
        };
        let Some(copy_of) = duplicates.next().flatten() else {
            continue;
        };
        let reason = match copy_of {
            Duplicate::Stored => "Looks like an application you already have.".to_owned(),
            Duplicate::Earlier(place) => format!("Looks like line {}.", lines[place]),
        };
        row.is_copy = true;
        if imported.anyway {
            row.remarks.push(format!("{reason} It is added anyway."));
        } else {
            row.skipped = Some(reason);
            *item = None;
        }
    }
    let count = |skipped: bool| {
        let rows = preview.rows.iter();
        let count = rows.filter(|row| row.skipped.is_some() == skipped).count();
        u32::try_from(count).unwrap_or(u32::MAX)
    };
    (preview.to_add, preview.to_skip) = (count(false), count(true));
    if preview.blocked.is_none() && preview.to_add == 0 {
        preview.blocked = Some("There is nothing new to add from this file.".into());
    }
    Ok(Plan { preview, items })
}

/// A row of cells and the line it is on.
type Row = (u32, Vec<String>);

fn read(
    request: &ImportRequest,
    today: Date,
) -> Result<(ImportPreview, Vec<Option<Imported>>), Problem> {
    let Table {
        names,
        first_width,
        rows,
        has_names,
        names_needed,
        is_own_export,
    } = table(&request.text, request.has_names)?;
    let fields = chosen_fields(request.columns.as_deref(), &names, is_own_export)?;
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
        .map(|word| (stage_key(&word.word), word.stage))
        .collect();

    let reading = Reading {
        names: &names,
        fields: &fields,
        meaning: &meaning,
        order,
        today,
    };
    let (mut previews, mut items) = (Vec::new(), Vec::new());
    let mut notes = 0;
    for (line, cells) in &rows {
        let (mut row, item) = reading.row(*line, cells);
        notes += row.notes.len();
        if notes > MAX_NOTES {
            return Err(Problem::invalid(
                "The notes from this file would be too long for JobHelm. Leave out some columns, \
                 or split it into smaller files.",
            ));
        }
        let is_long = cells.len() > first_width
            && (cells[first_width..].iter().any(|cell| !cell.is_empty())
                || rows.iter().any(|(_, other)| other.len() < cells.len()));
        if is_long {
            row.remarks.insert(
                0,
                "This row has more cells than the first one. A comma in the middle of a cell may \
                 have split it, so check the company and the role."
                    .into(),
            );
        }
        previews.push(row);
        items.push(item.map(|item| Imported {
            anyway: request.add_anyway.contains(line),
            ..item
        }));
    }
    let blocked = if names_needed {
        Some("Say whether the first row has the names of the columns.")
    } else if !fields.contains(&ImportField::Company) {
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
    let columns = described(names, &fields, &rows);
    let preview = ImportPreview {
        columns,
        stage_words,
        date_order: order,
        date_order_needed,
        names_needed,
        has_names,
        rows: previews,
        to_add: 0,
        to_skip: 0,
        blocked: blocked.map(str::to_owned),
    };
    Ok((preview, items))
}

/// The columns with their first few values.
fn described(names: Vec<String>, fields: &[ImportField], rows: &[Row]) -> Vec<ImportColumn> {
    names
        .into_iter()
        .zip(fields)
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
        .collect()
}

/// What each column holds: what the user says, or else a guess.
fn chosen_fields(
    columns: Option<&[ImportField]>,
    names: &[String],
    is_own_export: bool,
) -> Result<Vec<ImportField>, Problem> {
    let fields = match columns {
        Some(columns) if columns.len() == names.len() => columns.to_vec(),
        Some(_) => {
            return Err(Problem::invalid(
                "The columns do not fit this file. Choose the file again.",
            ));
        }
        None => guess_fields(names, is_own_export),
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
    Ok(fields)
}

/// The rows of a file that are not empty.
struct Table {
    /// A name for every column of every row.
    names: Vec<String>,
    /// How many cells the first row has.
    first_width: usize,
    rows: Vec<Row>,
    has_names: bool,
    /// The user has to say whether the first row has names.
    names_needed: bool,
    /// JobHelm made this file.
    is_own_export: bool,
}

fn table(text: &str, has_names: Option<bool>) -> Result<Table, Problem> {
    // One kind of line end, so that lines are counted as an editor shows them.
    let text = text.trim_start_matches('\u{feff}');
    let text = &text.replace("\r\n", "\n").replace('\r', "\n");
    let delimiter = delimiter(text);
    if let Some(line) = loose_quote(text, delimiter) {
        return Err(Problem::invalid(format!(
            "On line {line} a cell starts with a quote that is not closed at its end, so JobHelm \
             cannot tell where the cell ends. Correct it, or save the file as CSV from your \
             spreadsheet again."
        )));
    }
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut rows: Vec<Row> = Vec::new();
    let mut lines = Lines {
        text,
        at: 0,
        line: 1,
    };
    for record in reader.records() {
        let record = record.map_err(|_| {
            Problem::invalid(
                "JobHelm could not read this file. Save it as CSV from your spreadsheet, and try \
                 again.",
            )
        })?;
        if record.len() > MAX_COLUMNS {
            return Err(Problem::invalid(format!(
                "This file has more than {MAX_COLUMNS} columns, so it does not look like a list of \
                 applications. Delete the columns you do not need, and try again."
            )));
        }
        let cells: Vec<String> = record.iter().map(|cell| cell.trim().to_owned()).collect();
        if cells.iter().all(String::is_empty) {
            continue;
        }
        let start = record.position().map_or(0, csv::Position::byte);
        let line = lines.line_of(usize::try_from(start).unwrap_or(usize::MAX));
        rows.push((line, cells));
        if rows.len() > MAX_ROWS + 1 {
            return Err(Problem::invalid(format!(
                "This file has more than {MAX_ROWS} rows. Split it into smaller files."
            )));
        }
    }
    let first = rows.first().map(|(_, cells)| cells.clone());
    let first = first.unwrap_or_default();
    let first_width = first.len();
    let is_known = |name: &String| {
        let name = fold(name);
        NAMES.iter().any(|(field, known)| {
            matches!(field, ImportField::Company | ImportField::Role)
                && known.contains(&name.as_str())
        })
    };
    // "Applied" is a name for a column, and also what people write in one. A name
    // for the company or the role leaves no doubt.
    let knows_one = first.iter().any(is_known);
    let names_needed = has_names.is_none() && !knows_one && !rows.is_empty();
    let has_names = has_names.unwrap_or(knows_one || rows.len() != 1);
    let long = |name: &String| name.chars().nth(MAX_NAME).is_some();
    if has_names && let Some(column) = first.iter().position(long) {
        return Err(Problem::invalid(format!(
            "The name of column {} has more than {MAX_NAME} letters. Check that the first row has \
             the names of the columns, and shorten that one.",
            column + 1
        )));
    }
    if has_names && !rows.is_empty() {
        rows.remove(0);
    }
    let is_own_export = has_names && read_own_export(&first, &mut rows);
    if rows.is_empty() {
        return Err(Problem::invalid(
            "This file has no applications in it. It needs one row for each application, and a \
             first row with the names of the columns.",
        ));
    }
    let widest = rows.iter().map(|(_, cells)| cells.len()).max().unwrap_or(0);
    let names = (0..first_width.max(widest))
        .map(|index| {
            let name = first
                .get(index)
                .filter(|name| has_names && !name.is_empty());
            name.map_or_else(|| format!("Column {}", index + 1), Clone::clone)
        })
        .collect();
    Ok(Table {
        names,
        first_width,
        rows,
        has_names,
        names_needed,
        is_own_export,
    })
}

/// Takes the marks that protect a spreadsheet out of JobHelm's own export, and says
/// whether it is one. Columns may have been moved or added since.
fn read_own_export(names: &[String], rows: &mut [Row]) -> bool {
    let is_own = HEADER
        .iter()
        .all(|own| names.iter().any(|name| name == own));
    if is_own {
        for (_, cells) in rows {
            for (cell, name) in cells.iter_mut().zip(names) {
                if HEADER.contains(&name.as_str()) {
                    *cell = as_written(cell);
                }
            }
        }
    }
    is_own
}

/// Counts lines as an editor shows them. The reader of the file passes over empty
/// ones without counting them.
struct Lines<'a> {
    text: &'a str,
    at: usize,
    line: u32,
}

impl Lines<'_> {
    /// The line of a row, by where the reader found it. Rows come in order.
    fn line_of(&mut self, start: usize) -> u32 {
        let rest = self.text.get(start..).unwrap_or_default();
        let start = start + (rest.len() - rest.trim_start_matches('\n').len());
        let passed = self.text.get(self.at..start).unwrap_or_default();
        let lines = u32::try_from(passed.matches('\n').count()).unwrap_or(u32::MAX);
        self.line = self.line.saturating_add(lines);
        self.at = start;
        self.line
    }
}

/// The line of the first cell that starts with a quote and does not end with
/// one. What follows would be read into that cell, or the quote would be lost.
fn loose_quote(text: &str, delimiter: u8) -> Option<u32> {
    let delimiter = char::from(delimiter);
    let (mut line, mut opened) = (1, None);
    let mut at_start = true;
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '\n' {
            line += 1;
        }
        if opened.is_none() {
            if letter == '"' && at_start {
                opened = Some(line);
            }
            at_start = letter == delimiter || letter == '\n';
        } else if letter == '"' {
            match letters.peek() {
                // Two quotes stand for one in the text.
                Some('"') => {
                    letters.next();
                }
                Some(next) if *next != delimiter && *next != '\n' => return opened,
                _ => opened = None,
            }
        }
    }
    opened
}

/// What separates the cells: whatever splits the first row that has more than one
/// into most parts. A cell in quotes can hold every mark, and the end of a line.
fn delimiter(text: &str) -> u8 {
    const MARKS: [u8; 4] = *b"|\t;,";
    let mut counts = [0_usize; MARKS.len()];
    let mut quoted = false;
    for byte in text.bytes() {
        quoted ^= byte == b'"';
        if quoted {
            continue;
        }
        if byte == b'\n' && counts.iter().any(|count| *count > 0) {
            break;
        }
        for (count, mark) in counts.iter_mut().zip(MARKS) {
            *count += usize::from(byte == mark);
        }
    }
    let best = counts.iter().zip(MARKS).max_by_key(|(count, _)| **count);
    best.map_or(b',', |(_, mark)| mark)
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
fn guess_fields(names: &[String], is_own_export: bool) -> Vec<ImportField> {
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
                // Only the user leaves out a column of their own file.
                Some(ImportField::Skip) if !is_own_export => ImportField::Notes,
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

/// What tells the words for stages apart. A tick and a cross have no letters, and
/// are as different as any two words.
fn stage_key(cell: &str) -> String {
    let words = fold(cell);
    if words.is_empty() {
        cell.trim().to_owned()
    } else {
        words
    }
}

/// Words that turn what follows or comes before into its opposite. What is left
/// of "haven't" without its sign is "haven".
const NEGATIONS: &[&str] = &[
    "not",
    "no",
    "never",
    "without",
    "cancelled",
    "canceled",
    "haven",
    "hasn",
    "hadn",
    "didn",
    "don",
    "doesn",
    "wasn",
    "weren",
    "isn",
    "aren",
    "won",
    "couldn",
    "cannot",
    "havent",
    "hasnt",
    "didnt",
    "dont",
    "doesnt",
    "wasnt",
    "isnt",
    "wont",
    "nor",
    "non",
    "neither",
];

fn is_negated(words: &str) -> bool {
    words.split(' ').any(|word| NEGATIONS.contains(&word))
}

/// The interview in "rejected after interview", when the words leave no doubt
/// that there was one.
fn plain_interview(cell: &str) -> bool {
    static PLAIN: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(
            r"\b(after|post|following|at|since) (an? |the |my |one |two |three |\d |(first|second|third|final|last|1st|2nd|3rd) |(phone|video|panel|onsite|technical|in person|face to face) )*(interviews?|phone screen|final round)\b|\binterviewed\b",
        )
        .ok()
    });
    let words = fold(cell);
    let unsure = [
        "before",
        "until",
        "awaiting",
        "waiting",
        "pending",
        // Someone else had the interview.
        "they",
        "someone",
        "somebody",
        "other",
        "others",
        "another",
        "else",
        "candidate",
        "candidates",
    ];
    !is_negated(&words)
        && !words.split(' ').any(|word| unsure.contains(&word))
        && PLAIN.as_ref().is_some_and(|plain| plain.is_match(&words))
}

fn stage_words(
    rows: &[Row],
    fields: &[ImportField],
    chosen: &HashMap<String, Stage>,
) -> Vec<StageWord> {
    let chosen: HashMap<String, Stage> = chosen
        .iter()
        .map(|(word, stage)| (stage_key(word), *stage))
        .collect();
    let mut words: BTreeMap<String, StageWord> = BTreeMap::new();
    for cell in column(rows, fields, ImportField::Stage) {
        let word = words
            .entry(stage_key(cell))
            .or_insert_with_key(|key| StageWord {
                word: cell.to_owned(),
                count: 0,
                stage: chosen
                    .get(key)
                    .copied()
                    .or_else(|| guess_stage(&fold(cell))),
            });
        word.count += 1;
    }
    let mut words: Vec<StageWord> = words.into_values().collect();
    words.sort_by_key(|word| std::cmp::Reverse(word.count));
    words
}

/// What people write for a stage and nothing else. Anything longer can turn it into its
/// opposite, as "awaiting offer" and "hired someone else" do, so the user is asked.
const STAGE_PHRASES: &[(Stage, &[&str])] = &[
    (
        Stage::Saved,
        &[
            "saved",
            "wishlist",
            "wish list",
            "bookmarked",
            "interested",
            "to apply",
            "want to apply",
            "not applied",
            "not yet applied",
            "not applied yet",
            "planning to apply",
            "draft",
            "shortlist",
            "shortlisted",
        ],
    ),
    (
        Stage::Applied,
        &[
            "applied",
            "submitted",
            "sent",
            "application submitted",
            "application sent",
            "application received",
            "application complete",
            "applied online",
            "i applied",
            "awaiting response",
            "awaiting reply",
            "waiting",
            "pending",
            "in review",
            "under review",
            "no response",
            "no reply",
            "no response yet",
            "no reply yet",
        ],
    ),
    (
        Stage::Assessment,
        &[
            "assessment",
            "online assessment",
            "test",
            "online test",
            "skills test",
            "technical test",
            "take home",
            "take home test",
            "coding challenge",
            "coding test",
        ],
    ),
    (
        Stage::Interview,
        &[
            "interview",
            "interviews",
            "interviewing",
            "interviewed",
            "interview scheduled",
            "phone interview",
            "video interview",
            "first interview",
            "second interview",
            "final interview",
            "technical interview",
            "panel interview",
            "phone screen",
            "recruiter screen",
            "screening",
            "screening call",
            "onsite",
            "on site",
            "first round",
            "second round",
            "final round",
        ],
    ),
    (
        Stage::Offer,
        &[
            "offer",
            "offered",
            "offer received",
            "received offer",
            "got offer",
            "got an offer",
            "job offer",
        ],
    ),
    (
        Stage::Accepted,
        &[
            "accepted",
            "offer accepted",
            "accepted offer",
            "i accepted",
            "hired",
            "signed",
        ],
    ),
    (
        Stage::Rejected,
        &[
            "rejected",
            "rejection",
            "unsuccessful",
            "not selected",
            "not moving forward",
            "rejected by employer",
            "rejected after interview",
            "rejected after phone screen",
            "not selected after interview",
        ],
    ),
    (
        Stage::Withdrawn,
        &[
            "withdrawn",
            "withdrew",
            "i withdrew",
            "i declined",
            "offer declined",
            "declined offer",
            "i declined the offer",
            "turned down offer",
            "not interested",
        ],
    ),
];

/// What a cell for a stage means, when all of it is a phrase that leaves no doubt. A
/// date may follow.
fn guess_stage(words: &str) -> Option<Stage> {
    let is_date = |word: &str| {
        let number = word.trim_end_matches(|c: char| c.is_ascii_lowercase());
        let ending = &word[number.len()..];
        let is_number = !number.is_empty()
            && number.bytes().all(|byte| byte.is_ascii_digit())
            && matches!(ending, "" | "st" | "nd" | "rd" | "th");
        is_number || word == "on" || (word.len() > 2 && month_of(word).is_some())
    };
    let phrases = STAGE_PHRASES
        .iter()
        .flat_map(|(stage, phrases)| phrases.iter().map(move |phrase| (*stage, *phrase)));
    phrases
        .filter_map(|(stage, phrase)| Some((stage, words.strip_prefix(phrase)?)))
        .find(|(_, rest)| {
            rest.is_empty() || rest.starts_with(' ') && rest.split_whitespace().all(is_date)
        })
        .map(|(stage, _)| stage)
}

/// How a job was found, when the words leave no doubt. Comparing ways of finding
/// jobs is worth nothing when half of them are guessed wrongly.
fn guess_found_through(text: &str) -> Option<FoundThrough> {
    const SIGNS: &[(FoundThrough, &[&str])] = &[
        (
            FoundThrough::Referral,
            &[
                "referral",
                "referred",
                "friend",
                "colleague",
                "my network",
                "contact",
                "word of mouth",
            ],
        ),
        (
            FoundThrough::Recruiter,
            &[
                "recruiter",
                "agency",
                "agencies",
                "headhunter",
                "recruitment",
            ],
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
                "direct",
                "directly",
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
    let words = fold(text);
    if is_negated(&words) {
        return None;
    }
    let padded = format!(" {words} ");
    let mut fitting = SIGNS.iter().filter(|(_, signs)| {
        signs.iter().any(|sign| {
            padded.contains(&format!(" {sign} ")) || padded.contains(&format!(" {sign}s "))
        })
    });
    let way = fitting.next().map(|(way, _)| *way)?;
    fitting.next().is_none().then_some(way)
}

/// How the rows of a file are read.
struct Reading<'a> {
    names: &'a [String],
    fields: &'a [ImportField],
    meaning: &'a HashMap<String, Option<Stage>>,
    order: Option<DateOrder>,
    today: Date,
}

/// A row while its cells are being read.
struct Entry<'a> {
    draft: ApplicationDraft,
    notes: Vec<String>,
    remarks: Vec<String>,
    /// The cell about the stage, and what it means.
    stage: Option<(&'a str, Option<Stage>)>,
}

impl Entry<'_> {
    /// Keeps a cell in the notes, word for word.
    fn keep(&mut self, name: &str, cell: &str, remark: Option<String>) {
        self.remarks.extend(remark);
        self.notes.push(format!("{name}: {cell}"));
    }
}

impl Reading<'_> {
    fn row(&self, line: u32, cells: &[String]) -> (ImportRow, Option<Imported>) {
        let mut entry = Entry {
            draft: ApplicationDraft {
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
            },
            notes: Vec::new(),
            remarks: Vec::new(),
            stage: None,
        };
        for ((cell, field), name) in cells.iter().zip(self.fields).zip(self.names) {
            if !cell.is_empty() {
                self.cell(&mut entry, *field, name, cell);
            }
        }
        let Entry {
            mut draft,
            notes,
            remarks,
            stage,
        } = entry;
        draft.notes = notes.join("\n");
        // A day needs something to do on it.
        if draft.next_action.is_empty() && draft.next_action_on.is_some() {
            let mut columns = self.fields.iter().zip(self.names);
            let column = columns.find(|(field, _)| **field == ImportField::NextActionOn);
            draft.next_action = column.map_or_else(String::new, |(_, name)| name.clone());
        }
        let interviewed = stage.is_some_and(|(cell, _)| plain_interview(cell));
        let stage = match stage {
            Some((_, stage)) => stage,
            None if draft.applied_on.is_some() => Some(Stage::Applied),
            None => Some(Stage::Saved),
        };
        draft.stage = stage.unwrap_or(Stage::Saved);
        let closed_early = matches!(draft.stage, Stage::Rejected | Stage::Withdrawn);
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
            url: draft.url.clone(),
            found_through: draft.found_through,
            next_action: draft.next_action.clone(),
            next_action_on: draft.next_action_on,
            notes: draft.notes.clone(),
            skipped: skipped.map(str::to_owned),
            is_copy: false,
            remarks,
        };
        let item = skipped.is_none().then(|| Imported {
            draft,
            before: (closed_early && interviewed).then_some(Stage::Interview),
            anyway: false,
        });
        (row, item)
    }

    /// Stores a cell in its field. What the field cannot hold in full is kept
    /// in the notes.
    fn cell<'a>(&self, entry: &mut Entry<'a>, field: ImportField, name: &str, cell: &'a str) {
        let same = |other: &str| cell.to_lowercase() == other.to_lowercase();
        match field {
            ImportField::Company => cell.clone_into(&mut entry.draft.company),
            ImportField::Role => cell.clone_into(&mut entry.draft.role),
            ImportField::NextAction => cell.clone_into(&mut entry.draft.next_action),
            ImportField::Skip => {}
            ImportField::Notes if fold(name) == "notes" => entry.notes.insert(0, cell.to_owned()),
            ImportField::Notes => entry.keep(name, cell, None),
            ImportField::Stage => {
                let stage = self.meaning.get(&stage_key(cell)).copied().flatten();
                entry.stage = Some((cell, stage));
                if !stage.is_some_and(|stage| same(stage_name(stage))) {
                    entry.keep(name, cell, None);
                }
            }
            ImportField::AppliedOn | ImportField::NextActionOn => {
                // Nobody sent an application in the future, and plans do not reach far.
                let latest = if field == ImportField::AppliedOn {
                    self.today
                } else {
                    self.today.saturating_add(10.years())
                };
                let found = parse_date(cell, self.order, latest);
                let date = found.map(|found| found.date);
                if field == ImportField::AppliedOn {
                    entry.draft.applied_on = date;
                } else {
                    entry.draft.next_action_on = date;
                }
                let long_ago = self.today.saturating_sub(10.years());
                let remark = match found {
                    Some(found) if found.is_short && found.date < long_ago => format!(
                        "\"{cell}\" was read as {}. Is that right? It goes into the notes, too.",
                        found.date
                    ),
                    Some(found) if found.is_all => return,
                    Some(_) => format!(
                        "\"{cell}\" says more than a date. All of it goes into the notes, too."
                    ),
                    None => {
                        format!("The date \"{cell}\" could not be read. It goes into the notes.")
                    }
                };
                entry.keep(name, cell, Some(remark));
            }
            ImportField::Url => {
                if let Some(url) = web_link(cell) {
                    entry.draft.url = url;
                } else {
                    let remark = format!("\"{cell}\" is not a link. It goes into the notes.");
                    entry.keep(name, cell, Some(remark));
                }
            }
            ImportField::FoundThrough => {
                let way = guess_found_through(cell);
                entry.draft.found_through = way;
                // "LinkedIn" says more than "job board", so the word is kept too.
                if !way.is_some_and(|way| same(found_through_name(way))) {
                    entry.keep(name, cell, None);
                }
            }
        }
    }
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
        let weekday = FORMS.as_ref().and_then(|forms| forms.weekday.find(date));
        let date = &date[weekday.map_or(0, |found| found.end())..];
        let Some((_, first, second, _)) = numbers(date) else {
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

/// The ways people write a date. Each starts where the cell does, or after the
/// day of the week.
struct DateForms {
    iso: Regex,
    numbers: Regex,
    day_month: Regex,
    month_day: Regex,
    weekday: Regex,
    time: Regex,
}

static FORMS: LazyLock<Option<DateForms>> = LazyLock::new(|| {
    let form = |pattern: &str| Regex::new(&format!("(?i)^(?:{pattern})")).ok();
    Some(DateForms {
        iso: form(r"(?<year>\d{4})([-/.])(?<month>\d{1,2})[-/.](?<day>\d{1,2})")?,
        numbers: form(r"(?<first>\d{1,2})[/.-](?<second>\d{1,2})[/.-](?<year>\d{4}|\d{2})")?,
        day_month: form(
            r"(?<day>\d{1,2})(?:st|nd|rd|th)?[\s-]*(?:of\s+)?(?<name>[a-z]{3,9})\.?,?[\s-]*(?<year>\d{4}|\d{2})",
        )?,
        month_day: form(
            r"(?<name>[a-z]{3,9})\.?[\s-]*(?<day>\d{1,2})(?:(?:st|nd|rd|th)?,?\s+|,|-)(?<year>\d{4}|\d{2})",
        )?,
        weekday: form(
            r"(?<weekday>mon|tue|wed|thu|fri|sat|sun)(?:day|s|sday|nesday|r|rs|rsday|urday)?\.?,?\s+",
        )?,
        time: form(r"[T\s,]*(?:00?:00)(?::00(?:\.0+)?)?\s*(?:Z|UTC|GMT|\+00:?00)?$")?,
    })
});

/// A date at the start of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FoundDate {
    date: Date,
    /// The date says everything that the cell does.
    is_all: bool,
    /// The year has two numbers, which can also be a day: 26-03-04.
    is_short: bool,
}

/// A date such as 03/04/2026 or 3.4.26, its first two numbers, and its length.
fn numbers(cell: &str) -> Option<(Captures<'_>, i8, i8, usize)> {
    let found = FORMS.as_ref()?.numbers.captures(cell)?;
    let end = whole(cell, &found)?;
    let number = |name: &str| found[name].parse::<i8>().ok();
    let (first, second) = (number("first")?, number("second")?);
    Some((found, first, second, end))
}

/// The end of a match, unless it stops in the middle of something: the "10" of
/// "Mar 4 10:30" is no year.
fn whole(cell: &str, found: &Captures<'_>) -> Option<usize> {
    let end = found.get(0)?.end();
    let rest = &cell[end..];
    let goes_on = rest.starts_with([':', '/', '.', '-'])
        && rest[1..].starts_with(|c: char| c.is_ascii_digit());
    let time_follows = rest
        .strip_prefix(['T', 't'])
        .is_some_and(|time| time.starts_with(|c: char| c.is_ascii_digit()));
    let joined = rest.starts_with(char::is_alphanumeric) && !time_follows;
    // The "10" of "4 Mar 10 am" is no year either.
    let next = rest
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let is_hour = found.name("year").is_some_and(|year| year.len() == 2)
        && matches!(
            next.as_str(),
            "am" | "a.m." | "pm" | "p.m." | "h" | "hrs" | "uhr" | "o'clock"
        );
    (!goes_on && !joined && !is_hour).then_some(end)
}

/// The date with the year that was found. A year of two numbers is the last one
/// that fits before `latest`: "98" is 1998. One that fits nowhere is no date.
fn dated(found: &Captures<'_>, month: i8, day: i8, latest: Date) -> Option<Date> {
    const EARLIEST: i16 = 1950;
    let year: i16 = found["year"].parse().ok()?;
    if found["year"].len() > 2 {
        return Date::new(year, month, day).ok();
    }
    [2000, 1900]
        .into_iter()
        .map(|century| century + year)
        .filter(|year| *year >= EARLIEST)
        .filter_map(|year| Date::new(year, month, day).ok())
        .find(|date| *date <= latest)
}

fn parse_date(cell: &str, order: Option<DateOrder>, latest: Date) -> Option<FoundDate> {
    if let Ok(days) = cell.parse::<i32>() {
        // A spreadsheet's own number for a day, when it lost its format.
        let start = jiff::civil::date(1899, 12, 30);
        let date = (30_000..80_000)
            .contains(&days)
            .then(|| start.checked_add(days.days()).ok());
        return date.flatten().map(|date| FoundDate {
            date,
            is_all: true,
            is_short: false,
        });
    }
    let forms = FORMS.as_ref()?;
    let weekday = forms.weekday.captures(cell);
    let start = weekday
        .as_ref()
        .and_then(|found| found.get(0))
        .map_or(0, |found| found.end());
    let text = &cell[start..];
    let (date, end) = date_at_start(forms, text, order, latest)?;
    let fits = weekday.is_none_or(|found| {
        let name = format!("{:?}", date.weekday()).to_lowercase();
        name.starts_with(&found["weekday"].to_lowercase())
    });
    let rest = text[end..].trim();
    Some(FoundDate {
        date,
        is_all: fits && (rest.is_empty() || forms.time.is_match(rest)),
        is_short: !text[..end].contains(&date.year().to_string()),
    })
}

fn date_at_start(
    forms: &DateForms,
    text: &str,
    order: Option<DateOrder>,
    latest: Date,
) -> Option<(Date, usize)> {
    let number = |found: &Captures<'_>, name: &str| found[name].parse::<i8>().ok();
    if let Some(found) = forms.iso.captures(text)
        && let Some(end) = whole(text, &found)
    {
        let (month, day) = (number(&found, "month")?, number(&found, "day")?);
        return Some((dated(&found, month, day, latest)?, end));
    }
    if let Some((found, first, second, end)) = numbers(text) {
        let (day, month) = match (first > 12, second > 12, order) {
            (true, false, _) => (first, second),
            (false, true, _) => (second, first),
            _ if first == second => (first, second),
            (_, _, Some(DateOrder::DayFirst)) => (first, second),
            (_, _, Some(DateOrder::MonthFirst)) => (second, first),
            (_, _, None) => return None,
        };
        return Some((dated(&found, month, day, latest)?, end));
    }
    [&forms.day_month, &forms.month_day]
        .into_iter()
        .find_map(|form| {
            let found = form.captures(text)?;
            let end = whole(text, &found)?;
            let day = number(&found, "day")?;
            let date = dated(&found, month_of(&found["name"])?, day, latest)?;
            Some((date, end))
        })
}

/// The month with this name, or with a name that starts like this.
fn month_of(name: &str) -> Option<i8> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let name = name.to_lowercase();
    let index = MONTHS.iter().position(|month| month.starts_with(&name))?;
    i8::try_from(index + 1).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(cell: &str, order: Option<DateOrder>) -> Option<(Date, bool)> {
        parse_date(cell, order, TODAY).map(|found| (found.date, found.is_all))
    }

    const TODAY: Date = jiff::civil::date(2026, 12, 1);

    #[test]
    fn a_year_of_two_numbers_is_never_in_the_future() {
        let year =
            |cell: &str, latest| parse_date(cell, None, latest).map(|found| found.date.year());
        assert_eq!(year("4 Mar 98", TODAY), Some(1998));
        assert_eq!(year("4 Mar 26", TODAY), Some(2026));
        assert_eq!(
            year("24 Dec 26", TODAY),
            None,
            "not this year, and not 1926"
        );
        assert_eq!(
            year("4 Mar 27", TODAY.saturating_add(10.years())),
            Some(2027)
        );
        assert_eq!(year("4 Mar 2098", TODAY), Some(2098), "it says so");
    }

    #[test]
    fn how_a_job_was_found_is_said_only_when_it_is_clear() {
        for (words, way) in [
            ("LinkedIn", Some(FoundThrough::JobBoard)),
            ("Two job boards", Some(FoundThrough::JobBoard)),
            ("a friend", Some(FoundThrough::Referral)),
            (
                "Referred by my old colleagues",
                Some(FoundThrough::Referral),
            ),
            ("Networking event", Some(FoundThrough::Event)),
            ("Company website", Some(FoundThrough::EmployerSite)),
            ("Recruitment agency", Some(FoundThrough::Recruiter)),
            ("Not a referral", None),
            ("LinkedIn - contacted by recruiter", None),
            ("Facebook group (no contact)", None),
            ("Director of Nursing", None),
            ("A friend at Indeed", None),
            ("Talking to people", None),
        ] {
            assert_eq!(guess_found_through(words), way, "{words}");
        }
    }

    #[test]
    fn dates_are_read_in_the_ways_people_write_them() {
        let march = jiff::civil::date(2026, 3, 4);
        for text in [
            "2026-03-04",
            "2026/3/4",
            "2026-03-04T00:00:00Z",
            "2026-03-04 00:00:00",
            "4 March 2026",
            "4 Mar 26",
            "Mar 4, 2026",
            "March 4th 2026",
            "Wed, 4 Mar 2026",
            "Wednesday 4th of March 2026",
            "4-Mar-26",
            "46085",
        ] {
            assert_eq!(date(text, None), Some((march, true)), "{text}");
        }
        let day_first = Some(DateOrder::DayFirst);
        assert_eq!(date("04/03/2026", day_first), Some((march, true)));
        assert_eq!(date("04.03.2026", day_first), Some((march, true)));
        let month_first = Some(DateOrder::MonthFirst);
        assert_eq!(date("3/4/26", month_first), Some((march, true)));
        assert_eq!(date("03/04/2026", None), None, "it could be either");
        // The date is clear, and the cell says more.
        for text in [
            "2026-03-04 spoke to Anna about shifts",
            "2026-03-04T09:30:00Z",
            "2026-03-04 09:30",
            "4 March 2026, second interview in Leeds",
            "4/3/2026?",
            "Monday 4 March 2026",
        ] {
            assert_eq!(date(text, day_first), Some((march, false)), "{text}");
        }
        for text in [
            "",
            "soon",
            "2026",
            "31/02/2026",
            "99/99/2026",
            "12",
            "Mar 4 10:30",
            "4 Mar 10:30",
            "4 Mar 10 am",
            "Mar 4, 10 a.m.",
            "4 Mar 10 pm",
            "4 Mar 20261",
            "4 Marching 2026",
            "before 4 March 2026",
            "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}",
        ] {
            assert_eq!(date(text, day_first), None, "{text}");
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
            ("no reply", Some(Stage::Applied)),
            ("not selected after interview", Some(Stage::Rejected)),
            ("not accepted", None),
            ("no offer", None),
            ("no interview", None),
            ("interview cancelled", None),
            ("not submitted", None),
            ("haven't applied", None),
            ("offer withdrawn", None),
            ("i withdrew", Some(Stage::Withdrawn)),
            ("accepted for interview", None),
            ("accepted offer after interview", None),
            ("failed interview", None),
            ("failed the online test", None),
            ("rejected, failed interview", None),
            ("Applied 3/4/2026", Some(Stage::Applied)),
            ("Interview - 12 May", Some(Stage::Interview)),
            ("Rejected on 4th March 2026", Some(Stage::Rejected)),
            ("Awaiting offer", None),
            ("Hired someone else", None),
            ("They hired internally", None),
            ("Accepted another offer", None),
            ("To be submitted", None),
            ("Declined interview", None),
            ("Offer rejected", None),
            ("Offer 50k", None),
        ] {
            assert_eq!(guess_stage(&fold(word)), stage, "{word}");
        }
    }

    #[test]
    fn an_interview_counts_only_when_the_words_say_there_was_one() {
        for words in [
            "Rejected after interview",
            "Rejected after the second interview",
            "No after 2 interviews",
            "Interviewed, then rejected",
            "Withdrew after phone screen",
        ] {
            let plain = plain_interview(words);
            assert_eq!(plain, !words.starts_with("No "), "{words}");
        }
        for words in [
            "Rejected",
            "Rejected before interview",
            "Rejected, no interview",
            "Not interviewed",
            "Rejected, interview cancelled",
            "Awaiting news after interview",
            "Rejected - they interviewed someone else",
            "Rejected, interviewed other candidates",
        ] {
            assert!(!plain_interview(words), "{words}");
        }
    }

    #[test]
    fn a_date_without_a_step_is_named_after_its_column() {
        let text =
            "Company,Role,Status,Deadline\nInitech,Clerk,Applied,2026-03-04\nAcme,Cook,Applied,\n";
        let (preview, items) = read(&request(text), TODAY).unwrap();
        let steps: Vec<&str> = preview
            .rows
            .iter()
            .map(|row| row.next_action.as_str())
            .collect();
        assert_eq!(steps, ["Deadline", ""]);
        let first = &items[0].as_ref().unwrap().draft;
        assert_eq!(first.next_action, "Deadline");
        assert!(first.next_action_on.is_some());
        let text = "Company,Role,Next step,Deadline\nInitech,Clerk,Call them,2026-03-04\n";
        let (preview, _) = read(&request(text), TODAY).unwrap();
        assert_eq!(preview.rows[0].next_action, "Call them");
    }

    #[test]
    fn a_quote_that_is_not_closed_is_found() {
        for (text, line) in [
            ("a,b\n\"c\",d\n", None),
            ("a,b\n\"c \"\"d\"\", e\n\",f\n", None),
            ("a,5\" pipe\n", None),
            ("a,b\nc,\"d\ne,f\ng,h\n", Some(2)),
            ("a,b\n\"c,d\n\"e\",f\n", Some(2)),
            ("a,b\n\"c\" Ltd,d\n", Some(2)),
        ] {
            assert_eq!(loose_quote(text, b','), line, "{text:?}");
        }
    }

    fn refusal(text: String) -> String {
        let request = ImportRequest {
            file_name: "a.csv".into(),
            text,
            columns: None,
            stages: HashMap::new(),
            date_order: None,
            has_names: None,
            add_anyway: Vec::new(),
        };
        read(&request, TODAY).unwrap_err().message
    }

    #[test]
    fn a_small_file_cannot_fill_the_memory() {
        let rows = "A,B,c\n".repeat(MAX_ROWS);
        let long_name = format!("Company,Role,{}\n{rows}", "x".repeat(200_000));
        assert!(refusal(long_name).contains("column 3 has more than 200 letters"));
        let wide = format!("Company,Role{}\nA,B\n", ",x".repeat(1_000_000));
        assert!(refusal(wide).contains("more than 200 columns"));
        let names = format!(",{}", "x".repeat(200)).repeat(100);
        let cells = ",y".repeat(100);
        let notes = format!(
            "Company,Role{names}\n{}",
            format!("A,B{cells}\n").repeat(MAX_ROWS)
        );
        assert!(refusal(notes).contains("too long for JobHelm"));
    }

    /// Small, and the same every time.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 >> 33).unwrap() % sides
        }

        fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
            from[self.roll(from.len())]
        }
    }

    /// Cells that people write, and some that are hard to read.
    const PARTS: &[&str] = &[
        "Acme",
        "Nurse",
        "C++",
        "'=1+1",
        "\"quoted\"",
        "a, b",
        "x; y",
        "two\nlines",
        "\u{2713}",
        "\u{2717}",
        "\u{23f3}",
        "Applied",
        "applied!",
        "Rejected after interview",
        "No offer",
        "Offer",
        "2026-03-04",
        "2026-03-04 spoke to Anna",
        "Mar 4 10:30",
        "3/4/26",
        "25/12/2026 9am",
        "4 May 2026 second interview in Leeds",
        "46085",
        "Mon 4 March 2026",
        "4 Mar 98",
        "soon",
        "LinkedIn",
        "Job board",
        "a friend",
        "acme.example/1",
        "https://acme.example/Jobs?id=7#x",
        "see email",
        "",
        "",
        "Caf\u{e9} \u{65e5}\u{672c}",
        "- call",
        "\tTab",
        "0",
    ];
    const HEADS: &[&str] = &[
        "Company",
        "Role",
        "Status",
        "Applied on",
        "Next step",
        "Next step date",
        "Link",
        "Source",
        "Notes",
        "Salary",
        "Id",
        "Added",
        "",
        "Other",
    ];

    /// Every date that the cells above start with, when the day comes first.
    const DATES: &[(&str, Date)] = &[
        ("2026-03-04", jiff::civil::date(2026, 3, 4)),
        ("3/4/26", jiff::civil::date(2026, 4, 3)),
        ("25/12/2026", jiff::civil::date(2026, 12, 25)),
        ("4 May 2026", jiff::civil::date(2026, 5, 4)),
        ("Mon 4 March 2026", jiff::civil::date(2026, 3, 4)),
        ("4 Mar 98", jiff::civil::date(1998, 3, 4)),
    ];

    fn date_in(cell: &str) -> Option<Date> {
        if cell == "46085" {
            return Some(jiff::civil::date(2026, 3, 4));
        }
        let found = DATES.iter().find(|(text, _)| cell.starts_with(text));
        found.map(|(_, date)| *date)
    }

    /// A file with random cells.
    struct RandomFile {
        text: String,
        /// What its columns are called, when it says so.
        heads: Option<Vec<String>>,
        /// The line and the cells of each row that is not empty.
        rows: Vec<(u32, Vec<String>)>,
    }

    fn random_file(dice: &mut Dice, is_named: bool) -> RandomFile {
        let width = 2 + dice.roll(8);
        let separator = dice.pick(&[",", ";", "\t"]);
        let mut text = String::new();
        let mut line = 1;
        let mut write = |cells: &[String], empty_lines: usize| {
            let quoted: Vec<String> = cells
                .iter()
                .map(|cell| format!("\"{}\"", cell.replace('"', "\"\"")))
                .collect();
            text.push_str(&"\r\n".repeat(empty_lines));
            let row = quoted.join(separator);
            let at = line + empty_lines;
            line = at + row.matches('\n').count() + 1;
            text.push_str(&row);
            text.push_str("\r\n");
            u32::try_from(at).unwrap()
        };
        let heads = is_named.then(|| {
            let mut heads = vec!["Company".to_owned(), "Role".to_owned()];
            heads.extend((2..width).map(|_| dice.pick(HEADS).to_owned()));
            write(&heads, 0);
            heads
        });
        let mut rows: Vec<(u32, Vec<String>)> = Vec::new();
        for _ in 0..=dice.roll(7) {
            // Some rows are shorter or longer than the first one.
            let length = (width + dice.roll(3)).saturating_sub(1);
            let mut cells = Vec::new();
            for _ in 0..length {
                let (one, two) = (dice.pick(PARTS), dice.pick(PARTS));
                cells.push(if dice.roll(3) == 0 {
                    format!("{one} {two}")
                } else {
                    one.to_owned()
                });
            }
            if let Some((_, before)) = rows.last()
                && before.len() > 1
                && dice.roll(3) > 0
            {
                // The same company and role again.
                cells.splice(0..1, before[..1].to_vec());
                if cells.len() > 1 {
                    cells[1].clone_from(&before[1]);
                }
            }
            let at = write(&cells, dice.roll(5) / 3);
            if cells.iter().any(|cell| !cell.trim().is_empty()) {
                rows.push((at, cells));
            }
        }
        RandomFile { text, heads, rows }
    }

    /// True when the page shows all that a cell says.
    fn is_shown(row: &ImportRow, field: ImportField, cell: &str) -> bool {
        let only_a_date = ["2026-03-04", "3/4/26", "4 Mar 98", "46085"].contains(&cell);
        let in_its_field = match field {
            ImportField::Company => row.company == cell,
            ImportField::Role => row.role == cell,
            ImportField::NextAction => row.next_action == cell,
            ImportField::Url => row.url.ends_with(cell),
            ImportField::Stage => row
                .stage
                .is_some_and(|stage| stage_name(stage).eq_ignore_ascii_case(cell)),
            ImportField::FoundThrough => row
                .found_through
                .is_some_and(|way| found_through_name(way).eq_ignore_ascii_case(cell)),
            ImportField::AppliedOn => only_a_date && row.applied_on.is_some(),
            ImportField::NextActionOn => only_a_date && row.next_action_on.is_some(),
            // The user chose nothing here, so nothing may be left out.
            ImportField::Notes | ImportField::Skip => false,
        };
        in_its_field || row.notes.contains(cell)
    }

    /// Fails when a row was left out as a copy of something that is not added, or
    /// that is plainly another application.
    fn check_copy(plan: &Plan, row: &ImportRow) {
        let reason = row.skipped.as_deref().unwrap();
        let line = reason.strip_prefix("Looks like line ").unwrap();
        let line: u32 = line.trim_end_matches('.').parse().unwrap();
        let rows = &plan.preview.rows;
        let other = rows.iter().find(|other| other.line == line).unwrap();
        assert!(line < row.line && other.skipped.is_none(), "{row:?}");
        let name = |row: &ImportRow| (row.company.to_lowercase(), row.role.to_lowercase());
        assert_eq!(name(row), name(other));
        if let (Some(one), Some(two)) = (row.applied_on, other.applied_on) {
            assert!((one - two).get_days().abs() <= 30, "{row:?} {other:?}");
        }
        assert!(row.url.is_empty() || other.url.is_empty() || row.url == other.url);
    }

    fn request(text: &str) -> ImportRequest {
        ImportRequest {
            file_name: "a.csv".into(),
            text: text.into(),
            columns: None,
            stages: HashMap::new(),
            date_order: Some(DateOrder::DayFirst),
            has_names: None,
            add_anyway: Vec::new(),
        }
    }

    /// Answers the questions about a random file, as a person would.
    fn answered(file: &RandomFile, dice: &mut Dice) -> ImportRequest {
        let mut request = request(&file.text);
        let (preview, _) = read(&request, TODAY).unwrap();
        assert_eq!(preview.names_needed, file.heads.is_none(), "{}", file.text);
        if file.heads.is_none() {
            assert!(preview.blocked.is_some());
            request.has_names = Some(false);
            let (preview, _) = read(&request, TODAY).unwrap();
            let mut free = vec![
                ImportField::Stage,
                ImportField::AppliedOn,
                ImportField::NextAction,
                ImportField::NextActionOn,
                ImportField::Url,
                ImportField::FoundThrough,
            ];
            let mut columns = vec![ImportField::Company, ImportField::Role];
            while columns.len() < preview.columns.len() {
                let notes = free.is_empty() || dice.roll(4) == 0;
                columns.push(if notes {
                    ImportField::Notes
                } else {
                    free.swap_remove(dice.roll(free.len()))
                });
            }
            columns.truncate(preview.columns.len());
            request.columns = Some(columns);
        }
        let (preview, _) = read(&request, TODAY).unwrap();
        request.stages = preview
            .stage_words
            .iter()
            .map(|word| (word.word.clone(), word.stage.unwrap_or(Stage::Rejected)))
            .collect();
        request
    }

    /// The one rule of an import, whatever the file looks like: every row is
    /// there, with its line, and every cell of it is stored in full or kept in
    /// the notes. What is added is what the page shows.
    #[test]
    fn nothing_in_a_file_is_lost() {
        let mut dice = Dice(0x2545_F491_4F6C_DD1D);
        let mut store = Store::in_memory().unwrap();
        let (mut added, mut copies, mut dates) = (0, 0, 0);
        for round in 0..4_000 {
            let file = random_file(&mut dice, round % 2 == 0);
            if file.rows.is_empty() {
                continue;
            }
            let request = answered(&file, &mut dice);
            let (preview, items) = read(&request, TODAY).unwrap();
            let plan = settle(&store, preview, items).unwrap();
            let rows = &plan.preview.rows;
            let lines: Vec<u32> = rows.iter().map(|row| row.line).collect();
            let expected: Vec<u32> = file.rows.iter().map(|(line, _)| *line).collect();
            assert_eq!(lines, expected, "{:?}", file.text);
            for (((_, cells), row), item) in file.rows.iter().zip(rows).zip(&plan.items) {
                assert_eq!(row.skipped.is_none(), item.is_some());
                for (cell, column) in cells.iter().zip(&plan.preview.columns) {
                    let cell = cell.trim();
                    let is_kept = cell.is_empty() || is_shown(row, column.field, cell);
                    assert!(is_kept, "{cell:?} in {column:?} is lost: {row:?}");
                    let date = match column.field {
                        ImportField::AppliedOn => row.applied_on,
                        ImportField::NextActionOn => row.next_action_on,
                        _ => continue,
                    };
                    assert_eq!(date, date_in(cell), "{cell:?}");
                    dates += u32::from(date.is_some());
                }
                if let Some(Imported { draft, .. }) = item {
                    added += 1;
                    let stored = (&draft.company, &draft.role, &draft.notes, &draft.url);
                    assert_eq!(stored, (&row.company, &row.role, &row.notes, &row.url));
                    let stored = (draft.applied_on, draft.next_action_on, draft.found_through);
                    assert_eq!(
                        stored,
                        (row.applied_on, row.next_action_on, row.found_through)
                    );
                } else if row.is_copy {
                    copies += 1;
                    check_copy(&plan, row);
                }
            }
            let to_add = plan.preview.to_add;
            if round % 10 == 0 && to_add > 0 {
                let items: Vec<Imported> = plan.items.into_iter().flatten().collect();
                let done = store.import("a.csv", &items, Timestamp::now()).unwrap();
                assert_eq!((done.added, done.duplicates), (to_add, 0));
                store.undo_import(done.id.unwrap()).unwrap();
            }
        }
        assert!(
            added > 5_000 && copies > 300 && dates > 500,
            "{added} {copies} {dates}"
        );
    }
}
