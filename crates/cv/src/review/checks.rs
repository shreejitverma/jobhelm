//! The checks, what they cost, and how each one decides.

use super::dates::Style;
use super::document::{Document, Item, Section};
use super::patterns::{
    BIRTH_DATE, BROKEN_EMAIL, DOUBLED, EMAIL, ID_NUMBER, MARITAL, NI_NUMBER, PHONE, PHONE_LABEL,
    TRAITS,
};
use super::spelling::{self, Slip};
use crate::dictionary::is_common;
use crate::model::{CvFormat, CvGroup, CvPlace, CvSeverity};
use crate::words::{count_words, fold, tokens};
use std::cell::LazyCell;
use std::collections::HashMap;

/// What supports a check. `docs/CV_CHECKS.md` names the sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    /// A large randomised trial supports it.
    Strong,
    /// Only an association, which may have another cause.
    Weak,
    /// Common advice and our own judgment.
    Judgment,
}

/// One check: what it looks for, and the most it can take off the score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Check {
    /// Stable name.
    pub code: &'static str,
    /// The part of the score it belongs to.
    pub group: CvGroup,
    /// How much it matters.
    pub severity: CvSeverity,
    /// Most points it takes off.
    pub points: u32,
    /// What supports it.
    pub evidence: Evidence,
    /// When it reports something, in plain words.
    pub about: &'static str,
}

macro_rules! checks {
    ($($name:ident = $code:literal $group:ident $severity:ident $points:literal $evidence:ident $about:literal;)*) => {
        $(pub(super) const $name: Check = Check {
            code: $code,
            group: CvGroup::$group,
            severity: CvSeverity::$severity,
            points: $points,
            evidence: Evidence::$evidence,
            about: $about,
        };)*
        const CHECKS: &[Check] = &[$($name),*];
    };
}

checks! {
    TOO_LITTLE_TEXT = "too_little_text" Writing High 35 Judgment "Fewer than 50 words, so there is almost nothing to read.";
    SPELLING = "spelling" Writing High 14 Strong "A word is certainly misspelled: 5 points for the first, and 3 for each more.";
    GRAMMAR = "grammar" Writing Medium 8 Strong "A small grammar slip, such as 'could of' or 'more then 80': 3 points for the first, and 2 for each more.";
    CHECK_WORDS = "check_words" Writing Medium 6 Strong "A word is one slip away from an everyday word, and could also be a name or a term: 2 points each.";
    CAPITALS = "capitals" Writing Low 2 Weak "Most points start with a capital letter, and a few do not.";
    REPEATED_WORD = "repeated_word" Writing Low 2 Strong "The same small word appears twice in a row.";
    FEW_RESULTS = "few_results" Writing Medium 6 Judgment "At least 4 points about work, and fewer than 1 in 4 shows a number or a result.";
    LONG_PARAGRAPHS = "long_paragraphs" Writing Medium 3 Judgment "A paragraph has more than 90 words.";
    WEAK_OPENINGS = "weak_openings" Writing Low 3 Judgment "Two or more points open with words such as 'responsible for'.";
    LONG_POINTS = "long_points" Writing Low 1 Judgment "A bullet point has more than 50 words.";
    REPEATED_OPENINGS = "repeated_openings" Writing Low 1 Judgment "Four or more points, and a third of them all, start with the same word.";
    SHORT = "short" Writing Info 0 Weak "Fewer than 150 words.";
    LONG = "long" Writing Info 0 Weak "Longer than usual for the years of work.";

    EMAIL_MISSING = "email_missing" Contact High 10 Judgment "No email address in the text.";
    EMAIL_UNREADABLE = "email_unreadable" Contact High 10 Judgment "An email address is there, but broken by spaces or written in words.";
    PHONE_MISSING = "phone_missing" Contact Medium 5 Judgment "No phone number in the text.";
    CONTACT_IN_HEADER = "contact_in_header" Contact Medium 5 Judgment "The email address or phone number is only in the page header or footer.";

    PICTURE_OF_TEXT = "picture_of_text" Readable High 15 Judgment "A page is mostly a picture, with almost no text.";
    UNREADABLE_CHARACTERS = "unreadable_characters" Readable High 12 Judgment "More than 1 in 200 characters cannot be read.";
    COLUMNS = "columns" Readable Medium 6 Judgment "Text stands side by side in columns.";
    TEXT_BOXES = "text_boxes" Readable Medium 6 Judgment "Text is inside text boxes.";
    TABLES = "tables" Readable Medium 5 Judgment "At least 15 percent of the text is inside tables.";
    SPACED_LETTERS = "spaced_letters" Readable Medium 5 Judgment "A heading has a space between every letter.";
    FILE_FORMAT = "file_format" Readable Info 0 Judgment "The file is plain text or Markdown.";

    HEADINGS_MISSING = "headings_missing" Sections High 15 Judgment "No section heading that software would recognise.";
    EXPERIENCE_HEADING = "experience_heading_missing" Sections High 8 Judgment "There are dated entries, but no heading for experience, volunteering, projects, or education.";
    HEADING_SPELLING = "heading_spelling" Sections Medium 4 Strong "A section heading seems to be misspelled.";
    EDUCATION_HEADING = "education_heading_missing" Sections Low 2 Judgment "No heading for education, qualifications, or training.";
    SKILLS_HEADING = "skills_heading_missing" Sections Low 2 Judgment "No heading for skills, in a CV without publications.";
    LANGUAGE = "language_not_checked" Sections Info 0 Judgment "The CV is not in English, so headings and wording were not checked.";

    DATES_MISSING = "dates_missing" Dates High 8 Judgment "No job says when it was or how long it lasted, or the whole CV has neither.";
    DATE_UNCLEAR = "date_unclear" Dates Medium 4 Judgment "A date such as 03/04/2021, which means different days in different countries.";
    DATES_BACKWARDS = "dates_backwards" Dates Medium 4 Judgment "An end date is before its start date.";
    DATES_MIXED = "dates_mixed" Dates Low 2 Judgment "Some date ranges name the month, and others use numbers.";
    DATE_SHORT_YEAR = "date_short_year" Dates Low 2 Judgment "A year has only two digits.";
    YEARS_OPTION = "years_option" Dates Info 0 Strong "A year or more lies between two jobs, so writing how long each job lasted is offered as an option.";

    ID_NUMBER_SHOWN = "id_number" Privacy High 5 Judgment "A national identity, tax, social security, or passport number.";
    BIRTH_DATE_SHOWN = "birth_date" Privacy Medium 3 Judgment "A date of birth or an age.";
    MARITAL_STATUS = "marital_status" Privacy Medium 2 Judgment "Marital status.";
    PERSONAL_TRAITS = "personal_traits" Privacy Medium 2 Judgment "Gender, religion, ethnicity, height, or weight.";
    PHOTO = "photo" Privacy Low 2 Judgment "A picture near the top that could be a photo of the person.";

    JOB_TERMS_MISSING = "job_terms_missing" Writing Info 0 Weak "JobHelm found fewer than 1 in 5 of the words the job text asks for.";
    JOB_TEXT_UNCLEAR = "job_text_unclear" Writing Info 0 Judgment "No skills or qualifications were found in the job text.";
}

/// Every check, with its weight.
#[must_use]
pub fn checks() -> &'static [Check] {
    CHECKS
}

/// Something a check found.
pub(super) struct Found {
    pub check: Check,
    /// Points it takes off, at most those of the check.
    pub points: u32,
    pub message: String,
    pub fix: String,
    pub places: Vec<CvPlace>,
    /// The words it asks about, when it does.
    pub words: Vec<String>,
}

impl Found {
    pub(super) fn new(check: Check, message: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            check,
            points: check.points,
            message: message.into(),
            fix: fix.into(),
            places: Vec::new(),
            words: Vec::new(),
        }
    }

    /// Costs `first` points for one case and `more` for each other, up to the check's limit.
    fn costing(mut self, first: u32, more: u32, cases: usize) -> Self {
        let others = u32::try_from(cases.saturating_sub(1)).unwrap_or(u32::MAX);
        let points = first.saturating_add(more.saturating_mul(others));
        self.points = points.min(self.check.points);
        self
    }

    fn at(mut self, document: &Document<'_>, lines: impl IntoIterator<Item = usize>) -> Self {
        self.places = lines
            .into_iter()
            .take(5)
            .map(|line| document.place(line))
            .collect();
        self
    }
}

/// Fewer words than this cannot be judged as writing.
const LITTLE_TEXT: usize = 50;

pub(super) fn run(document: &Document<'_>, accepted_words: &[String]) -> Vec<Found> {
    let mut found = Vec::new();
    contact(document, &mut found);
    readable(document, &mut found);
    sections(document, &mut found);
    dates(document, &mut found);
    if document.words < LITTLE_TEXT {
        found.push(Found::new(
            TOO_LITTLE_TEXT,
            "There is almost no text here.",
            "Add what you have done: work, study, projects, volunteering, or care for others, with a few points on each.",
        ));
    } else if document.english {
        writing(document, accepted_words, &mut found);
    }
    length(document, &mut found);
    privacy(document, &mut found);
    found
}

fn has_phone(text: &str) -> bool {
    text.lines().any(|line| {
        let labelled = PHONE_LABEL.is_match(line);
        let dates = LazyCell::new(|| super::dates::find(line));
        PHONE.find_iter(line).any(|candidate| {
            let digits = candidate
                .as_str()
                .chars()
                .filter(char::is_ascii_digit)
                .count();
            // Numbers in Norway, Denmark, Singapore, and Hong Kong have eight.
            let enough = if labelled { 7 } else { 8 };
            (enough..=15).contains(&digits)
                && !super::dates::are_all(&dates, line, candidate.start(), candidate.end())
        })
    })
}

/// A real number right after its name. An office, a job title, and a year are none.
fn has_id_number(line: &str) -> bool {
    let dates = LazyCell::new(|| super::dates::find(line));
    let mut numbers = ID_NUMBER
        .captures_iter(line)
        .filter_map(|found| found.name("number"));
    NI_NUMBER.is_match(line)
        || numbers.any(|found| {
            let number = found.as_str();
            let digits = number.chars().filter(char::is_ascii_digit).count();
            let signs = number.chars().filter(|c| c.is_alphanumeric()).count();
            // "Passport 12000 applications" counts something.
            let has_words = number
                .split([' ', '-'])
                .any(|part| part.len() > 2 && part.chars().all(|c| c.is_ascii_alphabetic()));
            digits >= 4
                && signs >= 7
                && !has_words
                && !super::dates::are_all(&dates, line, found.start(), found.end())
        })
}

fn contact(document: &Document<'_>, found: &mut Vec<Found>) {
    let text = &document.cv.text;
    let edge = &document.cv.layout.header_footer;
    let (email, phone) = (EMAIL.is_match(text), has_phone(text));
    let (edge_email, edge_phone) = (EMAIL.is_match(edge), has_phone(edge));
    if !email && !edge_email {
        let broken = document
            .lines
            .iter()
            .position(|line| BROKEN_EMAIL.is_match(line.text));
        found.push(match broken {
            Some(line) => Found::new(
                EMAIL_UNREADABLE,
                "Your email address does not read as one.",
                "Write it in full on one line, without spaces, such as name@example.com.",
            )
            .at(document, [line]),
            None => Found::new(
                EMAIL_MISSING,
                "JobHelm found no email address.",
                "Add your email address near the top, as plain text. If it is there already, it may be part of a picture or hidden behind a link.",
            ),
        });
    }
    if !phone && !edge_phone {
        found.push(Found::new(
            PHONE_MISSING,
            "JobHelm found no phone number.",
            "Add a phone number near the top, with the country code if you apply abroad.",
        ));
    }
    if (!email && edge_email) || (!phone && edge_phone) {
        found.push(Found::new(
            CONTACT_IN_HEADER,
            "Your contact details are in the page header or footer.",
            "Move them into the main part of the page. Some systems skip headers and footers.",
        ));
    }
}

fn readable(document: &Document<'_>, found: &mut Vec<Found>) {
    let layout = &document.cv.layout;
    let characters = document
        .cv
        .text
        .chars()
        .filter(|c| !c.is_whitespace())
        .count();
    if layout.picture_pages > 0 {
        found.push(Found::new(
            PICTURE_OF_TEXT,
            "Part of your CV seems to be a picture, so its words cannot be read.",
            "Replace the picture with typed text, then export the file again.",
        ));
    }
    let lost = document
        .cv
        .text
        .chars()
        .filter(|c| is_unreadable(*c))
        .count()
        + usize::try_from(layout.unreadable_characters).unwrap_or(usize::MAX);
    if lost > 5 && lost.saturating_mul(200) > characters {
        found.push(Found::new(
            UNREADABLE_CHARACTERS,
            format!("{lost} characters in this file cannot be read as text."),
            "Use a common font such as Arial, Calibri, or Times New Roman, and export the file again. To check, copy the text out of the file and paste it into a plain document.",
        ));
    }
    if layout.columns {
        found.push(Found::new(
            COLUMNS,
            "Your CV is set in columns. Some systems read straight across and mix the columns up.",
            "Use one column, with each section below the last.",
        ));
    }
    if layout.text_boxes > 0 {
        found.push(Found::new(
            TEXT_BOXES,
            "Some of your text is in text boxes, which some systems skip.",
            "Move that text into the main part of the page.",
        ));
    }
    let in_tables = usize::try_from(layout.table_characters).unwrap_or(usize::MAX);
    if layout.tables > 0 && in_tables.saturating_mul(100) >= characters.saturating_mul(15) {
        found.push(Found::new(
            TABLES,
            "Much of your text is in tables. Some systems lose the order of the cells.",
            "Write those parts as normal lines and bullet points.",
        ));
    }
    let spaced: Vec<usize> = document
        .odd_headings
        .iter()
        .filter(|heading| heading.spaced)
        .map(|heading| heading.line)
        .collect();
    if !spaced.is_empty() {
        found.push(
            Found::new(
                SPACED_LETTERS,
                "A heading has a space between every letter, so software sees single letters and not a word.",
                "Type the heading as a normal word. Use the font settings if you want wider spacing.",
            )
            .at(document, spaced),
        );
    }
    if matches!(document.cv.format, CvFormat::Text | CvFormat::Markdown) {
        found.push(Found::new(
            FILE_FORMAT,
            "This is a plain text file. It reads well, but most employers ask for a PDF or Word file.",
            "When you apply, send the CV as PDF or DOCX, unless the employer asks for something else.",
        ));
    }
}

/// The replacement character, and the private area where fonts keep unnamed symbols.
const fn is_unreadable(c: char) -> bool {
    matches!(c, '\u{fffd}' | '\u{e000}'..='\u{f8ff}')
}

fn sections(document: &Document<'_>, found: &mut Vec<Found>) {
    if !document.english {
        found.push(Found::new(
            LANGUAGE,
            "This CV does not seem to be in English. JobHelm checked the file, contact details, dates, length, and private details, but not the headings or wording.",
            "Ask someone who knows the language to read the wording.",
        ));
        return;
    }
    let misspelled = || {
        document
            .odd_headings
            .iter()
            .filter(|heading| !heading.spaced)
    };
    if let Some(first) = misspelled().next() {
        found.push(
            Found::new(
                HEADING_SPELLING,
                format!("A heading looks like a misspelling of \"{}\".", first.meant),
                "Correct the spelling. Software looks for the usual word.",
            )
            .at(document, misspelled().map(|heading| heading.line)),
        );
    }
    if document.sections.len() == 1 {
        found.push(Found::new(
            HEADINGS_MISSING,
            "JobHelm found no section headings it knows.",
            "Put each part under a common heading on its own line, such as Experience, Education, and Skills.",
        ));
        return;
    }
    let shows_work = document.has(&[
        Section::Experience,
        Section::Volunteering,
        Section::Projects,
    ]);
    let studied = document.has(&[Section::Education, Section::Certifications]);
    // Under Education alone, dates belong to study, and awards and courses have dates too.
    if !shows_work
        && !studied
        && let Some(&(line, _)) = document.ranges.first()
    {
        found.push(
            Found::new(
                EXPERIENCE_HEADING,
                "There are entries with dates, but no heading that says they are experience.",
                "Put them under a heading such as Experience, Volunteering, or Projects.",
            )
            .at(document, [line]),
        );
    }
    if !studied {
        found.push(Found::new(
            EDUCATION_HEADING,
            "JobHelm found no heading for education or training.",
            "If you have any schooling, courses, licences, or certificates to show, list them under Education or Training.",
        ));
    }
    if !document.has(&[Section::Skills, Section::Publications]) {
        found.push(Found::new(
            SKILLS_HEADING,
            "JobHelm found no heading for skills.",
            "Add a short Skills section with the tools, methods, and languages you can use.",
        ));
    }
}

fn dates(document: &Document<'_>, found: &mut Vec<Found>) {
    let dated: Vec<usize> = document
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !super::dates::find(line.text).is_empty())
        .map(|(index, _)| index)
        .collect();
    let has_experience = document.has(&[Section::Experience]);
    // Entries may follow any work heading: "Experience", then "Internships".
    let work_dated = dated
        .iter()
        .any(|&line| document.section_of(line).shows_work());
    // How long a job lasted says as much as when it was.
    let has_durations = !document.durations.is_empty();
    if !has_durations && (dated.is_empty() || (has_experience && !work_dated)) {
        found.push(Found::new(
            DATES_MISSING,
            if has_experience {
                "Your jobs do not say when they were or how long they lasted."
            } else {
                "JobHelm found no dates."
            },
            "Add dates, such as March 2021 - June 2023, or how long it lasted, such as 2 years. Both are fine.",
        ));
    }
    if let Some(line) = document.gap() {
        found.push(
            Found::new(
                YEARS_OPTION,
                "There is some time between two of your jobs. Many people have that, and it costs no points.",
                "If you like, write how long each job lasted in place of its dates, such as \"Cook, Blue Door Cafe (3 years)\". In a UK study with 9,022 applications, CVs written that way got more replies. Keep the dates at hand, since some forms ask for them.",
            )
            .at(document, [line]),
        );
    }
    how_dates_are_written(document, found);
}

fn how_dates_are_written(document: &Document<'_>, found: &mut Vec<Found>) {
    let lines_with = |test: &dyn Fn(Style) -> bool| -> Vec<usize> {
        let mut lines: Vec<usize> = document
            .ranges
            .iter()
            .filter(|(_, range)| test(range.styles.0) || range.styles.1.is_some_and(test))
            .map(|(line, _)| *line)
            .collect();
        lines.dedup();
        lines
    };
    let unclear = lines_with(&|style| style == Style::Unclear);
    if !unclear.is_empty() {
        found.push(
            Found::new(
                DATE_UNCLEAR,
                "Some dates can be read in two ways. 03/04/2021 is March in some countries and April in others.",
                "Write the month as a word, such as March 2021. The day is not needed.",
            )
            .at(document, unclear),
        );
    }
    let short = lines_with(&|style| style == Style::ShortYear);
    if !short.is_empty() {
        found.push(
            Found::new(
                DATE_SHORT_YEAR,
                "Some years have only two digits, which software can misread.",
                "Write all four digits, such as 2019.",
            )
            .at(document, short),
        );
    }
    let backwards: Vec<usize> = document
        .ranges
        .iter()
        .filter(|(_, range)| {
            range.styles.0 != Style::Unclear
                && range.styles.1 != Some(Style::Unclear)
                && if range.to_the_month {
                    range.end < range.start
                } else {
                    range.end / 12 < range.start / 12
                }
        })
        .map(|(line, _)| *line)
        .collect();
    if !backwards.is_empty() {
        found.push(
            Found::new(
                DATES_BACKWARDS,
                "An end date is before its start date.",
                "Check both dates, and write the start date first.",
            )
            .at(document, backwards),
        );
    }
    let named = lines_with(&|style| style == Style::Named);
    let numeric = lines_with(&|style| style == Style::Numeric);
    if !named.is_empty() && !numeric.is_empty() {
        let fewer = if named.len() < numeric.len() {
            named
        } else {
            numeric
        };
        found.push(
            Found::new(
                DATES_MIXED,
                "Dates are written in different ways.",
                "Choose one way, such as March 2021, and use it for every date.",
            )
            .at(document, fewer),
        );
    }
}

/// Ways to open a point that hide what the person did.
const WEAK_OPENINGS_LIST: &[&str] = &[
    "responsible for",
    "duties included",
    "duties include",
    "my duties",
    "tasked with",
    "involved in",
    "worked on",
    "helped with",
    "helped to",
    "was responsible",
    "in charge of",
];

/// Words that tell what came of the work, in any field.
const RESULT_WORDS: &[&str] = &[
    "achieved",
    "attained",
    "awarded",
    "award",
    "won",
    "earned",
    "exceeded",
    "exceeding",
    "improved",
    "improving",
    "improvement",
    "increased",
    "increasing",
    "increase",
    "reduced",
    "reducing",
    "reduction",
    "cut",
    "cutting",
    "raised",
    "raising",
    "grew",
    "growing",
    "doubled",
    "tripled",
    "halved",
    "saved",
    "saving",
    "faster",
    "fewer",
    "resulting",
    "resulted",
    "led to",
    "so that",
    "which meant",
    "enabling",
    "enabled",
    "prevented",
    "preventing",
    "eliminated",
    "passed",
    "qualified",
    "promoted",
    "recognised",
    "recognized",
    "commended",
    "praised",
    "without",
    "zero",
    "on time",
    "on budget",
    "under budget",
    "within budget",
    "ahead of",
    "first visit",
    "first time",
    "now used",
    "adopted",
    "won back",
    "restored",
];

const NUMBER_WORDS: &[&str] = &[
    "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    "fifteen", "twenty", "thirty", "forty", "fifty", "hundred", "thousand", "million", "dozen",
];

fn shows_result(text: &str) -> bool {
    let folded = format!(
        " {} ",
        fold(text).replace([',', '.', ';', ':', '(', ')', '-'], " ")
    );
    text.chars().any(|c| c.is_ascii_digit())
        || RESULT_WORDS
            .iter()
            .chain(NUMBER_WORDS)
            .any(|word| folded.contains(&format!(" {word} ")))
}

fn writing(document: &Document<'_>, accepted_words: &[String], found: &mut Vec<Found>) {
    let points: Vec<&Item> = document
        .items
        .iter()
        .filter(|item| item.bullet && item.section.shows_work() && count_words(&item.text) >= 3)
        .collect();
    let plain: Vec<usize> = points
        .iter()
        .filter(|item| !shows_result(&item.text))
        .map(|item| item.line)
        .collect();
    let with_result = points.len() - plain.len();
    if points.len() >= 4 && with_result * 4 < points.len() {
        found.push(
            Found::new(
                FEW_RESULTS,
                format!("{} of your {} points say what you did, but not how much or what came of it.", plain.len(), points.len()),
                "Where you can, add a fact: how many people, how often, how fast, or what got better. Use only numbers you know to be true.",
            )
            .at(document, plain),
        );
    }
    slips(document, accepted_words, found);
    capitals(document, found);
    weak_openings(document, found);
    long_text(document, found);
    repeated(document, &points, found);
}

/// "Worked on the line" opens with "worked on", and "Worked one-to-one" does not.
fn opens_with(text: &str, opening: &str) -> bool {
    text.strip_prefix(opening)
        .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
}

/// True for a small word written twice by mistake. "Grades: A A B", "at AT&T", "in IN", and
/// "experience in in-house training" are right.
fn has_doubled_word(text: &str) -> bool {
    DOUBLED.captures_iter(text).any(|found| {
        let mut words = found.iter().skip(1).flatten();
        let (Some(first), Some(second)) = (words.next(), words.next()) else {
            return false;
        };
        let (one, two) = (first.as_str(), second.as_str());
        let same = one == two && one != "A" || two == one.to_lowercase() && one != two;
        let hyphen = |c: Option<char>| matches!(c, Some('-' | '\u{2010}' | '\u{2011}'));
        let joined = hyphen(text[..first.start()].chars().next_back())
            || hyphen(text[second.end()..].chars().next());
        // "a a b" are grades too.
        let more = text[second.end()..].split_whitespace().next();
        let graded =
            two == "a" && more.is_some_and(|word| word.trim_end_matches([')', ',']).len() == 1);
        same && !joined && !graded
    })
}

fn weak_openings(document: &Document<'_>, found: &mut Vec<Found>) {
    let weak: Vec<usize> = document
        .items
        .iter()
        .filter(|item| item.section.shows_work())
        .filter(|item| {
            let start = fold(&item.text);
            WEAK_OPENINGS_LIST
                .iter()
                .any(|opening| opens_with(&start, opening))
        })
        .map(|item| item.line)
        .collect();
    if weak.len() >= 2 {
        found.push(
            Found::new(
                WEAK_OPENINGS,
                format!("{} points open with words such as \"responsible for\", which hide what you did.", weak.len()),
                "Start with the action: \"Served 80 guests a night\" says more than \"Responsible for serving guests\".",
            )
            .at(document, weak),
        );
    }
}

fn long_text(document: &Document<'_>, found: &mut Vec<Found>) {
    let longer = |bullet: bool, limit: usize| -> Vec<usize> {
        document
            .items
            .iter()
            .filter(|item| {
                item.bullet == bullet
                    && !matches!(item.section, Section::Skills | Section::Publications)
            })
            .filter(|item| count_words(&item.text) > limit)
            .map(|item| item.line)
            .collect()
    };
    let paragraphs = longer(false, 90);
    if !paragraphs.is_empty() {
        found.push(
            Found::new(
                LONG_PARAGRAPHS,
                "A paragraph is very long. Readers skim, and may miss what matters in it.",
                "Split it into short bullet points, one idea in each.",
            )
            .at(document, paragraphs),
        );
    }
    let points = longer(true, 50);
    if !points.is_empty() {
        found.push(
            Found::new(
                LONG_POINTS,
                "A bullet point is very long.",
                "Keep each point to one or two lines. Split it, or cut the least useful part.",
            )
            .at(document, points),
        );
    }
}

fn repeated(document: &Document<'_>, points: &[&Item], found: &mut Vec<Found>) {
    let mut openings: HashMap<String, Vec<usize>> = HashMap::new();
    for item in points {
        if let Some(first) = tokens(&item.text).first()
            && item.text[first.start..first.end]
                .chars()
                .all(char::is_alphabetic)
        {
            openings
                .entry(first.stem.clone())
                .or_default()
                .push(item.line);
        }
    }
    let most = openings.into_iter().max_by(|(a, a_lines), (b, b_lines)| {
        a_lines.len().cmp(&b_lines.len()).then_with(|| b.cmp(a))
    });
    if let Some((_, lines)) = most
        && lines.len() >= 4
        && lines.len() * 3 >= points.len()
    {
        found.push(
            Found::new(
                REPEATED_OPENINGS,
                format!("{} points start with the same word.", lines.len()),
                "Vary the first word, so that each point shows something different you did.",
            )
            .at(document, lines),
        );
    }
    let doubled: Vec<usize> = document
        .items
        .iter()
        .filter(|item| has_doubled_word(&item.text))
        .map(|item| item.line)
        .collect();
    if !doubled.is_empty() {
        found.push(
            Found::new(
                REPEATED_WORD,
                "A small word appears twice in a row, such as \"the the\".",
                "Delete one of them.",
            )
            .at(document, doubled),
        );
    }
}

fn slips(document: &Document<'_>, accepted_words: &[String], found: &mut Vec<Found>) {
    let slips = spelling::find(document, accepted_words);
    let list = |slips: &[Slip], ask: bool| {
        let shown = slips.iter().take(6).map(|slip| {
            if ask {
                format!("\"{}\" (did you mean \"{}\"?)", slip.written, slip.meant)
            } else {
                format!("\"{}\" should be \"{}\"", slip.written, slip.meant)
            }
        });
        let shown = shown.collect::<Vec<_>>().join(", ");
        match slips.len().saturating_sub(6) {
            0 => shown,
            more => format!("{shown}, and {more} more"),
        }
    };
    let lines = |slips: &[Slip]| slips.iter().map(|slip| slip.line).collect::<Vec<_>>();
    let words = |slips: &[Slip]| {
        slips
            .iter()
            .map(|slip| slip.written.clone())
            .collect::<Vec<_>>()
    };
    if !slips.certain.is_empty() {
        let mut names =
            Found::new(
                SPELLING,
                format!("Spelling: {}.", list(&slips.certain, false)),
                "Correct it, or say that it is right if it is a name. Clean writing is the change with the best evidence that it helps people get hired.",
            )
            .costing(5, 3, slips.certain.len())
            .at(document, lines(&slips.certain));
        names.words = words(&slips.certain);
        found.push(names);
    }
    if !slips.unsure.is_empty() {
        let these = if slips.unsure.len() == 1 {
            "this word"
        } else {
            "these words"
        };
        let mut asks =
            Found::new(
                CHECK_WORDS,
                format!("Check {these}: {}.", list(&slips.unsure, true)),
                "Correct it if it is a slip. If it is a name or a word of your trade, leave it as it is.",
            )
            .costing(2, 2, slips.unsure.len())
            .at(document, lines(&slips.unsure));
        asks.words = words(&slips.unsure);
        found.push(asks);
    }
    if !slips.grammar.is_empty() {
        found.push(
            Found::new(
                GRAMMAR,
                format!("Grammar: {}.", list(&slips.grammar, false)),
                "Correct it, and read the line aloud once. Your ear often finds what your eye misses.",
            )
            .costing(3, 2, slips.grammar.len())
            .at(document, lines(&slips.grammar)),
        );
    }
}

fn capitals(document: &Document<'_>, found: &mut Vec<Found>) {
    let points: Vec<&Item> = document.items.iter().filter(|item| item.bullet).collect();
    let small: Vec<usize> = points
        .iter()
        .filter(|item| {
            let first = item.text.split_whitespace().next().unwrap_or_default();
            first.len() > 2
                && first.bytes().all(|byte| byte.is_ascii_lowercase())
                && is_common(first)
        })
        .map(|item| item.line)
        .collect();
    if points.len() >= 4 && !small.is_empty() && small.len() * 3 <= points.len() {
        found.push(
            Found::new(
                CAPITALS,
                "Most of your points start with a capital letter, and a few do not.",
                "Start each point the same way.",
            )
            .at(document, small),
        );
    }
}

/// Advice only. No good study shows that a longer or shorter CV gets more interviews.
fn length(document: &Document<'_>, found: &mut Vec<Found>) {
    let years = document.months_of_work() / 12;
    let words = document.words;
    if (LITTLE_TEXT..150).contains(&words) {
        found.push(Found::new(
            SHORT,
            format!("Your CV has about {words} words. That can be enough, and it leaves room for more."),
            "If there is more to tell, add what you did and what came of it. Study, projects, volunteering, and caring for family all count.",
        ));
    }
    // Lists of papers, talks, and grants make academic and medical CVs long, and that is normal.
    if document.has(&[Section::Publications]) {
        return;
    }
    let (usual_words, usual_pages) = match years {
        ..5 => (900, 2),
        5..15 => (1_400, 3),
        _ => (1_900, 4),
    };
    let pages = document.cv.layout.pages.unwrap_or(0);
    if words > usual_words || pages > usual_pages {
        let size = if words > usual_words {
            format!("about {words} words")
        } else {
            format!("{pages} pages")
        };
        found.push(Found::new(
            LONG,
            format!("Your CV has {size}, which is more than most people with your years of work use."),
            "Length alone does not decide. Check that the first page shows what matters most for the job, and cut what does not help.",
        ));
    }
}

const LEAVE_OUT: &str = "Leave it out unless employers in your country ask for it. In many countries, including the UK, the US, and Canada, they prefer not to see it.";

fn privacy(document: &Document<'_>, found: &mut Vec<Found>) {
    // Anywhere else such words are about the work or a school subject: a nurse checks dates of
    // birth, a nanny looks after children up to ten years old, and Religion is an exam.
    let personal = |index: usize| match document.section_of(index) {
        Section::Top => index < 15,
        Section::Contact | Section::Personal => true,
        _ => false,
    };
    let lines = |check: Check, pattern: &regex::Regex| -> Vec<usize> {
        document
            .lines
            .iter()
            .enumerate()
            .filter(|(index, line)| {
                let text = line.text.trim_start_matches("- ");
                if check == ID_NUMBER_SHOWN {
                    has_id_number(text)
                } else {
                    personal(*index) && pattern.is_match(text)
                }
            })
            .map(|(index, _)| index)
            .collect()
    };
    for (check, pattern, message, fix) in [
        (
            ID_NUMBER_SHOWN,
            &*ID_NUMBER,
            "Your CV seems to show an identity, tax, or passport number. Anyone who gets the file could misuse it.",
            "Delete it. An employer only needs it after they offer you the job.",
        ),
        (
            BIRTH_DATE_SHOWN,
            &*BIRTH_DATE,
            "Your CV shows your date of birth or age.",
            LEAVE_OUT,
        ),
        (
            MARITAL_STATUS,
            &*MARITAL,
            "Your CV shows your marital status.",
            LEAVE_OUT,
        ),
        (
            PERSONAL_TRAITS,
            &*TRAITS,
            "Your CV shows personal details such as gender or religion.",
            LEAVE_OUT,
        ),
    ] {
        let lines = lines(check, pattern);
        if !lines.is_empty() {
            found.push(Found::new(check, message, fix).at(document, lines));
        }
    }
    if document.cv.layout.portrait {
        found.push(Found::new(
            PHOTO,
            "There is a picture near the top. It may be a photo of you.",
            "If it is, leave it out unless employers in your country ask for it. In many countries, including the UK, the US, and Canada, they prefer not to see one.",
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_numbers_are_told_from_dates() {
        for phone in [
            "020 7946 0321",
            "029 2018 0123",
            "+44 1632 960 456",
            "(512) 555-0136",
            "22 33 44 55",
            "8123 4567",
            "Tel: 555-0136",
            "9123 4567",
            "0171/1234567",
            "+49 171 / 1234567",
            "Mobil 0171/1234567, 01.2021 - 12.2024",
            "+47 22334455",
            "07700 900142, since 2018",
        ] {
            assert!(has_phone(phone), "{phone}");
        }
        for other in [
            "Cook, 01.2021 - 12.2024",
            "01.2021 - 12.2024",
            "01/2021 - 12/2024",
            "2019/20 - 2021/22",
            "2018 - 2021",
            "12/03/2019 - 14/05/2020",
            "2018 2019 2020",
            "Room 1234567",
            "555-0136",
        ] {
            assert!(!has_phone(other), "{other}");
        }
    }

    #[test]
    fn an_opening_ends_with_its_word() {
        let finds = |points: &str| {
            let cv = crate::from_text(&format!("Ana Ruiz\n\nExperience\n{points}")).unwrap();
            let mut found = Vec::new();
            weak_openings(&Document::new(&cv, 2026), &mut found);
            !found.is_empty()
        };
        assert!(!finds(
            "- Worked one-to-one with pupils\n- Worked one-to-one with 3 cooks"
        ));
        assert!(!finds("- Worked only nights\n- Worked onsite with 3 cooks"));
        assert!(finds("- Worked on menus\n- Worked on the rota"));
        assert!(finds("- Responsible for: stock\n- In charge of 3 cooks"));
    }

    #[test]
    fn a_doubled_word_is_told_from_names_and_grades() {
        for right in [
            "Art (A A B)",
            "Art: a a b",
            "Grades A A A",
            "Engineer at AT&T",
            "Based in IN, United States",
            "Experience in in-house training",
            "Supplies to to-go counters",
            "Ran the sign-in in two languages",
            "An AN exam",
        ] {
            assert!(!has_doubled_word(right), "{right}");
        }
        for wrong in [
            "Led the the team",
            "The the team",
            "Worked as a a cook",
            "A a cook",
            "Cooked for for 80 guests",
            "LED THE THE TEAM",
        ] {
            assert!(has_doubled_word(wrong), "{wrong}");
        }
    }

    #[test]
    fn an_employer_after_an_at_sign_is_no_address() {
        for job in [
            "Engineer @ Stripe",
            "Engineer @ Booking.com",
            "engineer @ Stripe, 2019",
            "Cook @ the Blue Door. I cooked",
            "Talk @ EuroPython 2021",
        ] {
            assert!(!BROKEN_EMAIL.is_match(job), "{job}");
        }
        for broken in [
            "ana @ example.com",
            "ana.ruiz@ example.com",
            "ana.ruiz @example.co.uk",
            "Ana.Ruiz@example .com",
            "ana@example. com",
            "ana (at) example.com",
            "Email: ana at example.com",
        ] {
            assert!(BROKEN_EMAIL.is_match(broken), "{broken}");
        }
    }

    /// Advice to delete a job would be the worst this program can give.
    #[test]
    fn jobs_at_offices_are_not_identity_numbers() {
        for job in [
            "HM Passport Office, 2018 - 2021",
            "Passport Officer, Home Office, 2015 - 2018",
            "Passport Office 2018 - 2021",
            "Passport 2018 - 2021",
            "Social Security Administration, 03/2015 - 04/2018",
            "Social Security, 2015 - 2018",
            "National Insurance helpline, 0191 496 0000",
            "National Insurance team, June 2012 - May 2014",
            "Identity card project, 2009 - 2010",
            "Tax ID checks for 12000 clients",
            "Passport 12000 applications a year",
            "Passport: checked 15000 a year",
            "Aadhaar enrolment centre, 2016-2019",
            "PAN India sales, 2016 - 2019",
            "Cooked with a pan 1500 times a week",
            "SSN and passport checks, 2011-12 to 2014-15",
            "Handled passports, 2018 to present",
            "Belfast, NI 07700 900142",
            "Belfast, NI - 07700 900142",
            "Belfast, NI BT7 1NN 07700 900142",
        ] {
            assert!(!has_id_number(job), "{job}");
        }
        for number in [
            "National Insurance number: QQ 12 34 56 C",
            "NI number QQ123456C",
            "NI: QQ 12 34 56 C",
            "NI no. QQ123456C",
            "SSN: 123-45-6789",
            "Social Security Number 123-45-6789",
            "Passport no. A1234567",
            "Passport: 123456789",
            "Aadhaar 1234 5678 9012",
            "PAN card: ABCDE1234F",
            "PAN: ABCDE1234F",
            "PAN ABCDE1234F",
            "PAN No. ABCDE1234F",
            "Tax ID is 12-3456789",
        ] {
            assert!(has_id_number(number), "{number}");
        }
    }

    #[test]
    fn ages_of_others_and_school_subjects_are_not_private_details() {
        let finds = |text: &str| {
            [&*BIRTH_DATE, &*MARITAL, &*TRAITS]
                .iter()
                .any(|pattern| pattern.is_match(text))
        };
        for about_work in [
            "Nanny for children up to 10 years old",
            "children up to 12 years old",
            "Taught children up to 12 years old",
            "Looked after twins who were 10 years old",
            "Age 11-16 teaching",
            "Age 60 and over: lunch clubs",
            "Ages 4 to 11",
            "aged 65 and over",
            "Cared for patients aged 65 to 90",
            "Single, double and triple glazing",
            "Married quarters manager",
            "Married with a strong sense of duty",
            "Born to cook",
        ] {
            assert!(!finds(about_work), "{about_work}");
        }
        for about_me in [
            "Date of birth: 4 May 1991",
            "DOB 04/05/1991",
            "Born on 4 May 1991",
            "Born in 1991",
            "Age: 34",
            "Age 34",
            "Leeds, age 34",
            "34 years old",
            "I am 34 years old",
            "I'm 34",
            "aged 34",
            "Marital status: single",
            "Married",
            "Leeds | married | 2 children",
            "Married with two children",
            "Gender: female",
        ] {
            assert!(finds(about_me), "{about_me}");
        }
    }

    #[test]
    fn private_details_are_looked_for_where_people_write_them() {
        let finds = |text: &str| {
            let cv = crate::from_text(text).unwrap();
            let mut found = Vec::new();
            privacy(&Document::new(&cv, 2026), &mut found);
            found
                .iter()
                .map(|found| found.check.code)
                .collect::<Vec<_>>()
        };
        for place in [
            "",
            "Contact\n",
            "Personal details\n",
            "Skills\nCooking\nContact\n",
        ] {
            assert_eq!(
                finds(&format!("Ana Ruiz\n{place}Gender: female")),
                ["personal_traits"],
                "{place}"
            );
        }
        for place in ["Skills\n", "Education\n", "Experience\n", "Summary\n"] {
            assert_eq!(
                finds(&format!("Ana Ruiz\n{place}Religion: grade A")),
                Vec::<&str>::new(),
                "{place}"
            );
        }
        // Without headings, only the first lines are about the person.
        let at = |line: usize| format!("Ana Ruiz\n{}Gender: female", "I cook.\n".repeat(line - 2));
        assert_eq!(finds(&at(15)), ["personal_traits"]);
        assert_eq!(finds(&at(16)), Vec::<&str>::new());
    }
}
