//! The checks, what they cost, and how each one decides.

use super::dates::Style;
use super::document::{Document, Item, Section};
use super::patterns::{
    BIRTH_DATE, BROKEN_EMAIL, DOUBLED, EMAIL, ID_NUMBER, MARITAL, PHONE, PHONE_LABEL, TRAITS,
};
use crate::model::{CvFormat, CvGroup, CvPlace, CvSeverity};
use crate::words::{count_words, fold, tokens};
use std::collections::HashMap;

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
    /// When it reports something, in plain words.
    pub about: &'static str,
}

macro_rules! checks {
    ($($name:ident = $code:literal $group:ident $severity:ident $points:literal $about:literal;)*) => {
        $(pub(super) const $name: Check = Check {
            code: $code,
            group: CvGroup::$group,
            severity: CvSeverity::$severity,
            points: $points,
            about: $about,
        };)*
        const CHECKS: &[Check] = &[$($name),*];
    };
}

checks! {
    EMAIL_MISSING = "email_missing" Contact High 10 "No email address in the text.";
    EMAIL_UNREADABLE = "email_unreadable" Contact High 10 "An email address is there, but broken by spaces or written in words.";
    PHONE_MISSING = "phone_missing" Contact Medium 5 "No phone number in the text.";
    CONTACT_IN_HEADER = "contact_in_header" Contact Medium 5 "The email address or phone number is only in the page header or footer.";

    PICTURE_OF_TEXT = "picture_of_text" Readable High 15 "A page is mostly a picture, with almost no text.";
    UNREADABLE_CHARACTERS = "unreadable_characters" Readable High 12 "More than 1 in 200 characters cannot be read.";
    COLUMNS = "columns" Readable Medium 6 "Text stands side by side in columns.";
    TEXT_BOXES = "text_boxes" Readable Medium 6 "Text is inside text boxes.";
    TABLES = "tables" Readable Medium 5 "At least 15 percent of the text is inside tables.";
    SPACED_LETTERS = "spaced_letters" Readable Medium 5 "A heading has a space between every letter.";
    FILE_FORMAT = "file_format" Readable Info 0 "The file is plain text or Markdown.";

    HEADINGS_MISSING = "headings_missing" Sections High 20 "No section heading that software would recognise.";
    EXPERIENCE_HEADING = "experience_heading_missing" Sections High 10 "There are dated entries, but no heading for experience, volunteering, projects, or education.";
    EDUCATION_HEADING = "education_heading_missing" Sections Low 3 "No heading for education, qualifications, or training.";
    SKILLS_HEADING = "skills_heading_missing" Sections Low 3 "No heading for skills, in a CV without publications.";
    HEADING_SPELLING = "heading_spelling" Sections Medium 4 "A section heading seems to be misspelled.";
    LANGUAGE = "language_not_checked" Sections Info 0 "The CV is not in English, so headings and wording were not checked.";

    DATES_MISSING = "dates_missing" Dates High 10 "No year in the experience section, or none in the whole CV.";
    DATE_UNCLEAR = "date_unclear" Dates Medium 5 "A date such as 03/04/2021, which means different days in different countries.";
    DATES_BACKWARDS = "dates_backwards" Dates Medium 5 "An end date is before its start date.";
    DATES_MIXED = "dates_mixed" Dates Low 4 "Some date ranges name the month, and others use numbers.";
    DATE_SHORT_YEAR = "date_short_year" Dates Low 3 "A year has only two digits.";

    TOO_LITTLE_TEXT = "too_little_text" Writing High 15 "Fewer than 50 words, so the writing cannot be judged.";
    FEW_RESULTS = "few_results" Writing Medium 5 "At least 4 points about work, and fewer than 1 in 4 shows a number or a result.";
    LONG_PARAGRAPHS = "long_paragraphs" Writing Medium 4 "A paragraph has more than 90 words.";
    WEAK_OPENINGS = "weak_openings" Writing Low 4 "Two or more points open with words such as 'responsible for'.";
    SPELLING = "spelling" Writing Medium 3 "A common word is misspelled.";
    LONG_POINTS = "long_points" Writing Low 2 "A bullet point has more than 50 words.";
    REPEATED_OPENINGS = "repeated_openings" Writing Low 2 "Four or more points, and a third of them all, start with the same word.";
    REPEATED_WORD = "repeated_word" Writing Low 1 "The same small word appears twice in a row.";

    VERY_SHORT = "very_short" Length Medium 10 "Fewer than 80 words.";
    SHORT = "short" Length Low 4 "Fewer than 150 words, with 3 or more years of work.";
    VERY_LONG = "very_long" Length Medium 8 "Far longer than usual for the years of work.";
    LONG = "long" Length Low 4 "Longer than usual for the years of work.";

    ID_NUMBER_SHOWN = "id_number" Privacy High 5 "A national identity, tax, social security, or passport number.";
    BIRTH_DATE_SHOWN = "birth_date" Privacy Medium 3 "A date of birth or an age.";
    MARITAL_STATUS = "marital_status" Privacy Medium 2 "Marital status.";
    PERSONAL_TRAITS = "personal_traits" Privacy Medium 2 "Gender, religion, ethnicity, height, or weight.";
    PHOTO = "photo" Privacy Low 2 "A picture near the top that could be a photo of the person.";

    JOB_TERMS_MISSING = "job_terms_missing" Writing Info 0 "The job text asks for things the CV does not mention.";
    JOB_TEXT_UNCLEAR = "job_text_unclear" Writing Info 0 "No skills or qualifications were found in the job text.";
}

/// Every check, with its weight.
#[must_use]
pub fn checks() -> &'static [Check] {
    CHECKS
}

/// Something a check found.
pub(super) struct Found {
    pub check: Check,
    pub message: String,
    pub fix: String,
    pub places: Vec<CvPlace>,
}

impl Found {
    pub(super) fn new(check: Check, message: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            check,
            message: message.into(),
            fix: fix.into(),
            places: Vec::new(),
        }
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

pub(super) fn run(document: &Document<'_>) -> Vec<Found> {
    let mut found = Vec::new();
    contact(document, &mut found);
    readable(document, &mut found);
    sections(document, &mut found);
    dates(document, &mut found);
    if document.words < LITTLE_TEXT {
        found.push(Found::new(
            TOO_LITTLE_TEXT,
            "There is too little text to judge the writing.",
            "Add what you have done: work, study, projects, volunteering, or care for others, with a few points on each.",
        ));
    } else if document.english {
        writing(document, &mut found);
    }
    length(document, &mut found);
    privacy(document, &mut found);
    found
}

fn has_phone(text: &str) -> bool {
    text.lines().any(|line| {
        let labelled = PHONE_LABEL.is_match(line);
        PHONE.find_iter(line).any(|candidate| {
            let candidate = candidate.as_str();
            let digits = candidate.chars().filter(char::is_ascii_digit).count();
            let years = candidate
                .split(|c: char| !c.is_ascii_digit())
                .filter(|group| !group.is_empty())
                .all(|group| {
                    group.len() == 4 && (group.starts_with("19") || group.starts_with("20"))
                });
            let enough = if labelled { 7 } else { 9 };
            !years && (enough..=15).contains(&digits)
        })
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
    if !shows_work
        && let Some(&(line, _)) = document.ranges.iter().find(|(line, _)| {
            !matches!(
                document.section_of(*line),
                Section::Education | Section::Certifications
            )
        })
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
    if dated.is_empty() || (has_experience && !work_dated) {
        found.push(Found::new(
            DATES_MISSING,
            if has_experience {
                "Your experience has no dates."
            } else {
                "JobHelm found no dates."
            },
            "Add the month and year you started and finished each job or course, such as March 2021 - June 2023.",
        ));
    }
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

/// Misspellings that are never right, and what was meant.
const MISSPELLINGS: &[(&str, &str)] = &[
    ("acheived", "achieved"),
    ("acheivement", "achievement"),
    ("accomodate", "accommodate"),
    ("accomodation", "accommodation"),
    ("adress", "address"),
    ("aquired", "acquired"),
    ("assisstant", "assistant"),
    ("begining", "beginning"),
    ("buisness", "business"),
    ("calender", "calendar"),
    ("catagory", "category"),
    ("collegue", "colleague"),
    ("collegues", "colleagues"),
    ("comittee", "committee"),
    ("commited", "committed"),
    ("communciation", "communication"),
    ("curiculum", "curriculum"),
    ("definately", "definitely"),
    ("developement", "development"),
    ("enviroment", "environment"),
    ("experiance", "experience"),
    ("experienece", "experience"),
    ("goverment", "government"),
    ("knowlege", "knowledge"),
    ("liason", "liaison"),
    ("maintainance", "maintenance"),
    ("maintenence", "maintenance"),
    ("managment", "management"),
    ("occured", "occurred"),
    ("organisaton", "organisation"),
    ("profesional", "professional"),
    ("recieved", "received"),
    ("responsability", "responsibility"),
    ("responsable", "responsible"),
    ("seperate", "separate"),
    ("succesful", "successful"),
];

fn writing(document: &Document<'_>, found: &mut Vec<Found>) {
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
    weak_openings(document, found);
    long_text(document, found);
    repeated(document, &points, found);
    spelling(document, found);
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
                .any(|opening| start.starts_with(opening))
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
        .filter(|item| DOUBLED.is_match(&item.text))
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

fn spelling(document: &Document<'_>, found: &mut Vec<Found>) {
    let mut first = None;
    let mut lines = Vec::new();
    for (index, line) in document.lines.iter().enumerate() {
        if line.heading {
            continue;
        }
        let wrong = tokens(line.text).into_iter().find_map(|token| {
            let word = fold(&line.text[token.start..token.end]);
            MISSPELLINGS.iter().find(|(wrong, _)| *wrong == word)
        });
        if let Some(wrong) = wrong {
            first.get_or_insert(wrong);
            lines.push(index);
        }
    }
    if let Some((wrong, right)) = first {
        found.push(
            Found::new(
                SPELLING,
                format!("\"{wrong}\" is a misspelling of \"{right}\"."),
                "Correct it, and run a spelling check over the whole CV. JobHelm only knows a few common mistakes.",
            )
            .at(document, lines),
        );
    }
}

fn length(document: &Document<'_>, found: &mut Vec<Found>) {
    let years = document.months_of_work() / 12;
    let words = document.words;
    if words < 80 {
        found.push(Found::new(
            VERY_SHORT,
            format!("Your CV has about {words} words, which leaves a reader with questions."),
            "Add a few points on what you have done. Study, projects, volunteering, and caring for family all count.",
        ));
        return;
    }
    if words < 150 && years >= 3 {
        found.push(Found::new(
            SHORT,
            format!("Your CV has about {words} words for {years} years of work, which is short."),
            "Add two or three points to your recent jobs, with what you did and what came of it.",
        ));
        return;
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
    let fix = "Keep the last ten years in detail and shorten the rest. Cut anything that does not help with the jobs you want.";
    let message = format!(
        "Your CV has about {words} words. For your years of work, up to {usual_words} is usual."
    );
    if words * 10 > usual_words * 16 || pages > usual_pages + 2 {
        found.push(Found::new(VERY_LONG, message, fix));
    } else if words > usual_words {
        found.push(Found::new(LONG, message, fix));
    } else if pages > usual_pages {
        found.push(Found::new(
            LONG,
            format!(
                "Your CV has {pages} pages. For your years of work, up to {usual_pages} is usual."
            ),
            fix,
        ));
    }
}

const LEAVE_OUT: &str = "Leave it out unless employers in your country ask for it. In many countries, including the UK, the US, and Canada, they prefer not to see it.";

fn privacy(document: &Document<'_>, found: &mut Vec<Found>) {
    // Below the first sections, such words are about the work: a nurse checks dates of birth.
    let personal = |index: usize| {
        index < 15 && !document.section_of(index).shows_work()
            || matches!(
                document.section_of(index),
                Section::Top | Section::Contact | Section::Personal
            )
    };
    let lines = |pattern: &regex::Regex, anywhere: bool| -> Vec<usize> {
        document
            .lines
            .iter()
            .enumerate()
            .filter(|(index, _)| anywhere || personal(*index))
            .filter(|(_, line)| pattern.is_match(line.text.trim_start_matches("- ")))
            .map(|(index, _)| index)
            .collect()
    };
    for (check, pattern, anywhere, message, fix) in [
        (
            ID_NUMBER_SHOWN,
            &*ID_NUMBER,
            true,
            "Your CV seems to show an identity, tax, or passport number. Anyone who gets the file could misuse it.",
            "Delete it. An employer only needs it after they offer you the job.",
        ),
        (
            BIRTH_DATE_SHOWN,
            &*BIRTH_DATE,
            false,
            "Your CV shows your date of birth or age.",
            LEAVE_OUT,
        ),
        (
            MARITAL_STATUS,
            &*MARITAL,
            false,
            "Your CV shows your marital status.",
            LEAVE_OUT,
        ),
        (
            PERSONAL_TRAITS,
            &*TRAITS,
            false,
            "Your CV shows personal details such as gender or religion.",
            LEAVE_OUT,
        ),
    ] {
        let lines = lines(pattern, anywhere);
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
