//! Finding claims in a text that its sources do not support.
//!
//! This catches what has a recognisable form: numbers, dates, names, and known skills, tools,
//! and qualifications. It cannot catch a false claim made only of everyday words.

use jobhelm_cv::is_english_word;
use jobhelm_cv::terms::{self, TermKind};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

/// What kind of fact a warning is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum FactKind {
    /// An amount, a percentage, or a count.
    Number,
    /// A year, or a month with a year.
    Date,
    /// An employer, a place, a title, or another name.
    Name,
    /// A degree, licence, certificate, or registration.
    Qualification,
    /// Software, a system, or a programming language.
    Tool,
    /// Another skill.
    Skill,
}

/// Something a suggested text says that the sources do not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct FactWarning {
    /// What kind of fact it is.
    pub kind: FactKind,
    /// The words in question, as the text has them.
    pub text: String,
    /// What to do, in plain words.
    pub message: String,
}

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

const NUMBER_WORDS: [(&str, u32); 29] = [
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    ("dozen", 12),
    ("thirteen", 13),
    ("fourteen", 14),
    ("fifteen", 15),
    ("sixteen", 16),
    ("seventeen", 17),
    ("eighteen", 18),
    ("nineteen", 19),
    ("twenty", 20),
    ("thirty", 30),
    ("forty", 40),
    ("fifty", 50),
    ("sixty", 60),
    ("seventy", 70),
    ("eighty", 80),
    ("ninety", 90),
    ("hundred", 100),
    ("thousand", 1000),
];

/// Lists what `text` claims and none of the `sources` say.
///
/// For a CV edit the source is the CV. For a letter or an answer, pass the CV and the user's
/// notes; adding the posting stops warnings about the employer's own name, but also about
/// skills that only the posting names.
#[must_use]
pub fn check_facts(text: &str, sources: &[&str]) -> Vec<FactWarning> {
    let text = without_placeholders(text);
    let source = sources.join("\n");
    let mut found: Vec<(usize, FactKind, String)> = Vec::new();

    let known = terms::find(&source);
    let source_words = words(&source);
    let source_set: HashSet<String> = source_words
        .iter()
        .map(|word| word.folded.clone())
        .collect();
    let mut covered: Vec<(usize, usize)> = Vec::new();
    for term in terms::find(&text) {
        covered.push((term.start, term.end));
        let written = &text[term.start..term.end];
        // A needless warning costs a look, and a missed one can cost the job, so a claim that
        // says more than the source is not let through.
        let is_supported = known.iter().any(|other| other.shows(&term));
        // These are most often something else in a source that does not show them: an initial, a
        // grade, or a verb.
        let is_quoted = !matches!(written, "C" | "R" | "Go") && is_quoted(written, &source);
        if !is_supported && !is_quoted {
            let kind = match term.kind {
                TermKind::Qualification => FactKind::Qualification,
                TermKind::Tool => FactKind::Tool,
                TermKind::Skill => FactKind::Skill,
            };
            found.push((term.start, kind, written.to_owned()));
        }
    }

    let text_words = words(&text);
    let is_covered = |start: usize| {
        covered
            .iter()
            .any(|(from, to)| (*from..*to).contains(&start))
    };

    let source_dates = month_years(&source, &source_words);
    let text_dates = month_years(&text, &text_words);
    for date in &text_dates {
        let in_source = source_dates
            .iter()
            .any(|other| (other.month, other.year) == (date.month, date.year));
        if !in_source {
            found.push((
                date.start,
                FactKind::Date,
                text[date.start..date.end].to_owned(),
            ));
        }
    }
    let is_dated = |start: usize| {
        text_dates
            .iter()
            .any(|date| (date.start..date.end).contains(&start))
    };

    let source_amounts = amounts(&source, &source_words);
    let text_amounts = amounts(&text, &text_words);
    for amount in &text_amounts {
        let in_source = source_amounts.iter().any(|other| other.says(amount));
        if !in_source && !is_covered(amount.start) && !is_dated(amount.start) {
            let kind = if amount.is_year {
                FactKind::Date
            } else {
                FactKind::Number
            };
            found.push((
                amount.start,
                kind,
                text[amount.start..amount.end].to_owned(),
            ));
        }
    }
    let is_amount = |start: usize| {
        text_amounts
            .iter()
            .any(|amount| (amount.start..amount.end).contains(&start))
    };

    for name in names(&text, &text_words) {
        let of_name = || {
            text_words
                .iter()
                .filter(|word| (name.0..name.1).contains(&word.start) && word.folded != "of")
        };
        if of_name()
            .all(|word| is_covered(word.start) || is_amount(word.start) || is_dated(word.start))
        {
            continue;
        }
        let written = &text[name.0..name.1];
        // "University of Leeds" is new when the CV has a University of York and lives in Leeds.
        let is_new = of_name().any(|word| !source_set.contains(&word.folded))
            || (of_name().count() > 1 && !has_phrase(&source_words, &words(written)));
        if is_new {
            found.push((name.0, FactKind::Name, written.to_owned()));
        }
    }

    found.sort_by_key(|(start, _, _)| *start);
    let mut seen = HashSet::new();
    found
        .into_iter()
        .filter(|(_, _, text)| seen.insert(text.to_lowercase()))
        .map(|(_, kind, text)| FactWarning {
            kind,
            message: format!("\"{text}\" is not in your CV. Keep it only if it is true."),
            text,
        })
        .collect()
}

/// True when the source has the same words in a row, in any letter case.
fn is_quoted(written: &str, source: &str) -> bool {
    let (written, source) = (written.to_lowercase(), source.to_lowercase());
    // `R` is not in `R&D`, nor `C` in `C++`.
    let joins = |c: char| c.is_alphanumeric() || "&+#".contains(c);
    source.match_indices(&written).any(|(at, _)| {
        let before = source[..at].chars().next_back();
        let after = source[at + written.len()..].chars().next();
        !before.is_some_and(joins) && !after.is_some_and(joins)
    })
}

/// True when the source has these words in a row, whatever stands between them.
fn has_phrase(source: &[Word<'_>], phrase: &[Word<'_>]) -> bool {
    source.windows(phrase.len()).any(|words| {
        words
            .iter()
            .zip(phrase)
            .all(|(one, other)| one.folded == other.folded)
    })
}

/// Blanks out `[placeholders]`, which the user fills in, and keeps every position. One that
/// does not end on its line is no placeholder, and hides nothing.
fn without_placeholders(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let (before, from) = rest.split_at(open);
        out.push_str(before);
        let line = from.split('\n').next().unwrap_or(from);
        if let Some(close) = line.find(']') {
            out.extend(std::iter::repeat_n(' ', close + 1));
            rest = &from[close + 1..];
        } else {
            out.push('[');
            rest = &from[1..];
        }
    }
    out.push_str(rest);
    out
}

/// A month with its year.
struct MonthYear {
    month: usize,
    year: u32,
    start: usize,
    end: usize,
}

/// "April 2021", "Apr. 2021", and "04/2021".
fn month_years(text: &str, words: &[Word<'_>]) -> Vec<MonthYear> {
    let mut out: Vec<MonthYear> = words
        .windows(2)
        .filter(|pair| pair[1].is_year())
        .filter_map(|pair| {
            let between = &text[pair[0].end()..pair[1].start];
            let number = pair[0]
                .text
                .parse()
                .ok()
                .filter(|month| (1..=12).contains(month));
            let month = match between {
                "/" => number?,
                _ if between.chars().count() <= 3 => pair[0].month()? + 1,
                _ => return None,
            };
            Some(MonthYear {
                month,
                year: pair[1].text.parse().ok()?,
                start: pair[0].start,
                end: pair[1].end(),
            })
        })
        .collect();
    // "04.2021" is one word.
    out.extend(words.iter().filter_map(|word| {
        let (month, year) = word.text.split_once('.')?;
        let month = month
            .parse()
            .ok()
            .filter(|month| (1..=12).contains(month))?;
        (year.len() == 4).then_some(())?;
        Some(MonthYear {
            month,
            year: year.parse().ok()?,
            start: word.start,
            end: word.end(),
        })
    }));
    out
}

/// What an amount counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    None,
    Percent,
    Pounds,
    Dollars,
    Euros,
    OtherMoney,
}

/// A number with its scale and unit: "80k", "5 million", "30 percent", and "twelve".
struct Amount {
    value: f64,
    unit: Unit,
    is_year: bool,
    start: usize,
    end: usize,
}

impl Amount {
    /// True when this says the same as `other`, or more. "340,000" says less than "\u{a3}340,000".
    fn says(&self, other: &Self) -> bool {
        (self.value - other.value).abs() < 1e-6 * self.value.abs().max(1.0)
            && (other.unit == Unit::None || self.unit == other.unit)
    }
}

fn amounts(text: &str, words: &[Word<'_>]) -> Vec<Amount> {
    let mut out = Vec::new();
    let mut index = 0;
    while let Some(word) = words.get(index) {
        index += 1;
        let Some(mut value) = word.number() else {
            continue;
        };
        let mut end = word.end();
        // "5 million", "three hundred", "1.5 bn"
        while let Some(next) = words.get(index)
            && text[end..next.start]
                .chars()
                .all(|c| matches!(c, ' ' | '-'))
            && let Some(scale) = next.scale()
        {
            value *= scale;
            end = next.end();
            index += 1;
        }
        let before = text[..word.start].chars().next_back();
        let after = text[end..].trim_start();
        let follows = |names: &[&str]| {
            let after = after.to_lowercase();
            names.iter().any(|name| after.starts_with(name))
        };
        let unit = match before {
            Some('\u{a3}') => Unit::Pounds,
            Some('$') => Unit::Dollars,
            Some('\u{20ac}') => Unit::Euros,
            Some('\u{a5}' | '\u{20b9}') => Unit::OtherMoney,
            _ if follows(&["%", "percent", "per cent"]) => Unit::Percent,
            _ if follows(&["pounds", "gbp"]) => Unit::Pounds,
            _ if follows(&["dollars", "usd"]) => Unit::Dollars,
            _ if follows(&["euros", "eur "]) => Unit::Euros,
            _ => Unit::None,
        };
        out.push(Amount {
            value,
            unit,
            is_year: word.is_year(),
            start: word.start,
            end,
        });
    }
    out
}

/// Runs of words with a capital that their place in the sentence does not explain, such as
/// "Northfield General" and "University of Leeds".
fn names(text: &str, words: &[Word<'_>]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (index, word) in words.iter().enumerate() {
        if !word.is_name(text) {
            continue;
        }
        let joins = out.last().is_some_and(|&(_, end)| {
            let between = &text[end..word.start];
            between == " " || (between == " of " && words[index - 1].folded == "of")
        });
        match out.last_mut() {
            Some(last) if joins => last.1 = word.end(),
            _ => out.push((word.start, word.end())),
        }
    }
    out
}

struct Word<'a> {
    text: &'a str,
    folded: String,
    start: usize,
}

/// Splits at anything but letters, digits, and the marks inside numbers and names.
fn words(text: &str) -> Vec<Word<'_>> {
    let joins = |c: char| c.is_alphanumeric() || matches!(c, '.' | ',' | '\'' | '\u{2019}' | '&');
    let mut out = Vec::new();
    let mut from = 0;
    for piece in text.split(|c: char| !joins(c)) {
        let start = from;
        from += piece.len();
        from += text[from..].chars().next().map_or(0, char::len_utf8);
        let trimmed = piece.trim_start_matches(|c: char| !c.is_alphanumeric());
        let start = start + piece.len() - trimmed.len();
        let trimmed = trimmed.trim_end_matches(|c: char| !c.is_alphanumeric());
        // A comma joins digits, as in 2,300, and separates words.
        let mut offset = 0;
        for part in trimmed.split_inclusive(',') {
            let digits = trimmed.chars().next().is_some_and(|c| c.is_ascii_digit());
            let (part, whole) = if digits {
                (trimmed, true)
            } else {
                (part, false)
            };
            let word = part.trim_end_matches(',');
            if !word.is_empty() {
                let folded = word.to_lowercase().replace('\u{2019}', "'");
                let folded = folded.strip_suffix("'s").unwrap_or(&folded).to_owned();
                out.push(Word {
                    text: word,
                    folded,
                    start: start + offset,
                });
            }
            offset += part.len();
            if whole {
                break;
            }
        }
    }
    out
}

fn scale_of(word: &str) -> Option<f64> {
    Some(match word {
        "hundred" => 100.0,
        "k" | "thousand" => 1e3,
        "lakh" => 1e5,
        "m" | "mn" | "million" => 1e6,
        "crore" => 1e7,
        "b" | "bn" | "billion" => 1e9,
        _ => return None,
    })
}

impl Word<'_> {
    fn end(&self) -> usize {
        self.start + self.text.len()
    }

    /// The number the word is, with a scale that is part of it: `340k` is 340,000.
    fn number(&self) -> Option<f64> {
        if let Some((_, value)) = NUMBER_WORDS
            .iter()
            .find(|(name, _)| *name == self.folded || self.folded.strip_suffix('s') == Some(name))
        {
            return Some(f64::from(*value));
        }
        let split = self
            .folded
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',')))
            .unwrap_or(self.folded.len());
        let (digits, rest) = self.folded.split_at(split);
        let value: f64 = digits.replace(',', "").trim_end_matches('.').parse().ok()?;
        Some(value * scale_of(rest).unwrap_or(1.0))
    }

    /// The scale the word is on its own, after a number.
    fn scale(&self) -> Option<f64> {
        scale_of(self.folded.strip_suffix('s').unwrap_or(&self.folded))
    }

    fn is_year(&self) -> bool {
        self.text.len() == 4
            && self.text.bytes().all(|byte| byte.is_ascii_digit())
            && (self.text.starts_with("19") || self.text.starts_with("20"))
    }

    fn month(&self) -> Option<usize> {
        let word = self.folded.trim_end_matches('.');
        (word.len() >= 3).then(|| {
            MONTHS.iter().position(|month| {
                month.starts_with(word) || word == "sept" && *month == "september"
            })
        })?
    }

    /// True for a word with a capital that its place in the sentence does not explain.
    fn is_name(&self, text: &str) -> bool {
        // A currency belongs to the amount before it.
        if ["usd", "gbp", "eur"].contains(&self.folded.as_str()) {
            return false;
        }
        let mut letters = self.text.chars();
        let Some(first) = letters.next() else {
            return false;
        };
        if letters.clone().any(char::is_uppercase) {
            return true;
        }
        if !first.is_uppercase() || letters.next().is_none() || self.folded.starts_with("i'") {
            return false;
        }
        // A capital that only opens a sentence or a list item. "Head Chef - Savoy" and
        // "Employer: Google" open nothing, and "Google hired me" opens with a name.
        let before =
            text[..self.start].trim_end_matches([' ', '"', '\u{201c}', '\'', '\u{2018}', '(', '*']);
        let bullet = before
            .strip_suffix(['-', '\u{2022}'])
            .unwrap_or(before)
            .trim_end_matches(' ');
        let opens = bullet.is_empty()
            || bullet.ends_with('\n')
            || before.ends_with(['.', '!', '?', '\u{2022}']);
        !(opens && is_english_word(self.text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CV: &str = "Staff Nurse, Northfield General Hospital\nMarch 2021 - Present\nCare for twelve patients. Saved \u{a3}340,000 in 2022. BSc Nursing. Epic user. 30 percent fewer falls.";

    fn found(text: &str) -> Vec<(FactKind, String)> {
        check_facts(text, &[CV])
            .into_iter()
            .map(|warning| (warning.kind, warning.text))
            .collect()
    }

    #[test]
    fn rewording_the_same_facts_gives_no_warning() {
        for text in [
            "Cared for 12 patients a shift at Northfield General Hospital.",
            "Saved \u{a3}340k in 2022, with 30% fewer falls.",
            "Since March 2021: nurse at Northfield's general wards. I have a B.Sc. in nursing.",
            "Used Epic every day.\nLed handovers.",
            "Cared for [number of patients on the Acme ward] patients.",
            "",
        ] {
            assert_eq!(found(text), [], "{text}");
        }
    }

    #[test]
    fn each_kind_of_new_fact_is_flagged() {
        for (text, kind, words) in [
            ("Cared for 28 patients.", FactKind::Number, "28"),
            ("Cared for fifteen patients.", FactKind::Number, "fifteen"),
            ("Saved \u{a3}34,000 a year.", FactKind::Number, "34,000"),
            ("Cut falls by 30.5%.", FactKind::Number, "30.5"),
            ("Joined in 2019.", FactKind::Date, "2019"),
            ("Joined in April 2021.", FactKind::Date, "April 2021"),
            (
                "Nurse at Lakeside Clinic.",
                FactKind::Name,
                "Lakeside Clinic",
            ),
            ("AstraHealth nurse.", FactKind::Name, "AstraHealth"),
            ("Holds an NVQ.", FactKind::Qualification, "NVQ"),
            ("Kept records in Cerner.", FactKind::Tool, "Cerner"),
            ("Led triage.", FactKind::Skill, "triage"),
        ] {
            assert_eq!(found(text), [(kind, words.to_owned())], "{text}");
        }
    }

    #[test]
    fn another_qualification_is_flagged_although_it_is_of_the_same_kind() {
        for (cv, text, words) in [
            ("MSc Finance", "Holds an MBA", "MBA"),
            ("BA History", "Has a BSc", "BSc"),
            ("BEng Civil Engineering", "Has an LLB", "LLB"),
            ("bachelor's degree in law", "Has an LLB", "LLB"),
            ("CELTA, 2019", "Has a DELTA", "DELTA"),
            ("HGV Class 2 driver", "HGV Class 1 driver", "HGV Class 1"),
            ("OSHA 10 card, team of 30", "Has an OSHA 30 card", "OSHA 30"),
            (
                "Drove a forklift",
                "Has a forklift licence",
                "forklift licence",
            ),
            ("MIG welding", "TIG welding", "TIG welding"),
            ("British Sign Language (BSL)", "Uses ASL", "ASL"),
            ("Led R&D in C++", "Programs in R", "R"),
        ] {
            let found: Vec<String> = check_facts(text, &[cv])
                .into_iter()
                .map(|warning| warning.text)
                .collect();
            assert_eq!(found, [words], "{cv}: {text}");
        }
    }

    #[test]
    fn the_same_qualification_in_other_words_is_not_flagged() {
        for (cv, text) in [
            ("B.Sc. Nursing", "Has a BSc in nursing"),
            ("BSc Nursing", "Has a bachelor's degree in nursing"),
            ("MBA", "Has a master's degree"),
            ("HGV Class 2", "Has an HGV licence"),
            ("OSHA 10 card", "Has an OSHA 10 card"),
            ("OSHA 10 card", "Trained in OSHA rules"),
            ("bsc nursing", "Has a BSc"),
            ("TIG welding", "Welding and TIG"),
            ("K8s and Postgres", "Kubernetes and PostgreSQL"),
            ("Mentored juniors", "Mentoring juniors"),
        ] {
            assert_eq!(check_facts(text, &[cv]), [], "{cv}: {text}");
        }
    }

    #[test]
    fn a_narrower_claim_is_flagged_and_a_broader_one_is_not() {
        for (general, narrower) in [
            ("Ruby scripts", "Ruby on Rails scripts"),
            ("machining", "CNC machining"),
            ("cannulation", "IV cannulation"),
            ("troubleshooting", "electrical fault finding"),
            ("forecasting", "financial forecasting"),
            (".NET", "ASP.NET"),
            ("welding", "TIG welding"),
            ("sign language", "BSL"),
            ("HTML", "HTML5"),
            ("audit", "internal audit"),
            ("compliance", "regulatory compliance"),
            ("food safety", "HACCP"),
            ("counted stock in GIS", "counted stock in ArcGIS"),
        ] {
            assert_eq!(
                check_facts(narrower, &[general]).len(),
                1,
                "{general} to {narrower}"
            );
            assert_eq!(
                check_facts(general, &[narrower]),
                [],
                "{narrower} to {general}"
            );
        }
        // Neither says the other.
        for (one, other) in [
            ("network security", "cyber security"),
            ("fraud prevention", "fraud detection"),
            ("prepared content", "content marketing"),
        ] {
            assert_eq!(check_facts(other, &[one]).len(), 1, "{one} to {other}");
        }
        assert_eq!(
            check_facts("network security", &["cyber security"]).len(),
            1
        );
    }

    #[test]
    fn a_repeated_claim_is_flagged_once_and_notes_count_as_a_source() {
        assert_eq!(found("28 beds, and 28 patients").len(), 1);
        assert_eq!(
            check_facts("Cared for 28 patients", &[CV, "the ward has 28 beds"]),
            []
        );
        let warning = &check_facts("Used Cerner", &[CV])[0];
        assert_eq!(
            warning.message,
            "\"Cerner\" is not in your CV. Keep it only if it is true."
        );
    }

    #[test]
    fn any_text_is_safe_to_check() {
        for text in [
            "[[[",
            "]é[é",
            "\u{2019}\u{2019}",
            ",,,1,,2.",
            "é,É É",
            "1.",
            "中文 2024年",
        ] {
            let _ = check_facts(text, &[text]);
            assert_eq!(without_placeholders(text).len(), text.len());
        }
    }

    fn claims(text: &str, source: &str) -> Vec<String> {
        check_facts(text, &[source])
            .into_iter()
            .map(|warning| warning.text)
            .collect()
    }

    #[test]
    fn a_changed_amount_is_flagged_whatever_its_form() {
        for (source, text, claim) in [
            ("80 guests", "Ran an 80k budget", "80k"),
            ("team of 5", "Raised 5 million", "5 million"),
            ("340k saved", "Saved 340", "340"),
            ("three cooks", "Three hundred cooks", "Three hundred"),
            ("cut waste by 30", "Cut waste by 30%", "30"),
            ("30 patients", "30 percent of patients", "30"),
            ("handled 340,000 items", "Saved \u{a3}340,000", "340,000"),
            ("saved \u{a3}340,000", "Saved $340,000", "340,000"),
            ("2 million users", "2 billion users", "2 billion"),
            ("1.5m users", "15m users", "15m"),
            ("a dozen cooks", "twenty cooks", "twenty"),
        ] {
            assert_eq!(claims(text, source), [claim], "{source} to {text}");
        }
        for (source, text) in [
            ("\u{a3}340,000 saved", "Saved \u{a3}340k"),
            ("\u{a3}340,000 saved", "Saved 340,000"),
            ("5 million users", "5m users"),
            ("1.5 bn users", "1,500 million users"),
            ("300 cooks", "three hundred cooks"),
            ("twelve cooks", "a dozen cooks"),
            ("30 percent", "30%"),
            ("30 per cent", "30%"),
            ("10.0 points", "10 points"),
        ] {
            assert_eq!(
                claims(text, source),
                Vec::<String>::new(),
                "{source} to {text}"
            );
        }
    }

    #[test]
    fn a_month_belongs_to_its_year() {
        let source = "April 2019 - March 2021";
        assert_eq!(claims("I joined in April 2021", source), ["April 2021"]);
        assert_eq!(claims("I joined in March 2019", source), ["March 2019"]);
        assert_eq!(claims("I joined in June 2018", source), ["June 2018"]);
        for right in [
            "I joined in April 2019",
            "I left in Mar. 2021",
            "From 04/2019",
            "I may leave. 2021 was good",
        ] {
            assert_eq!(claims(right, source), Vec::<String>::new(), "{right}");
        }
        for source in ["04/2019", "04.2019", "Apr 2019"] {
            assert_eq!(
                claims("I joined in April 2019", source),
                Vec::<String>::new(),
                "{source}"
            );
        }
    }

    #[test]
    fn an_open_bracket_hides_nothing_after_it() {
        assert_eq!(
            claims(
                "Dear [Hiring Manager,\nI worked at Google with 900 people",
                "I cook"
            ),
            ["Hiring Manager", "Google", "900"]
        );
        assert_eq!(
            claims(
                "Led a team of [number, grew sales 40% using Salesforce",
                "Led a team"
            ),
            ["40", "Salesforce"]
        );
        assert_eq!(
            claims("Dear [name], I know [Google\n and 900] people", "I cook"),
            ["Google", "900"]
        );
        assert_eq!(
            claims("I cook at [Savoy] and [900 guests]", "I cook"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn names_are_seen_wherever_they_stand() {
        for (source, text, name) in [
            ("head chef", "Head Chef - Savoy", "Savoy"),
            ("employer", "Employer: Google", "Google"),
            ("a cook", "I cook (Savoy)", "Savoy"),
            ("a cook", "- Zappos hired me", "Zappos"),
            ("a cook", "I cook. Zappos hired me", "Zappos"),
            (
                "University of York. Lives in Leeds",
                "I studied at the University of Leeds",
                "University of Leeds",
            ),
            (
                "Northfield Hospital, Lloyds Bank",
                "I worked at Northfield Bank",
                "Northfield Bank",
            ),
        ] {
            assert_eq!(claims(text, source), [name], "{source} to {text}");
        }
        for (source, text) in [
            (
                "led a team at Northfield General",
                "Led a team at Northfield General",
            ),
            (
                "led a team",
                "- Led a team\n\u{2022} Led a team. Led a team",
            ),
            ("led a team", "\"Led a team\""),
            (
                "University of Leeds",
                "I studied at the University of Leeds",
            ),
            ("university of leeds", "University of Leeds"),
        ] {
            assert_eq!(
                claims(text, source),
                Vec::<String>::new(),
                "{source} to {text}"
            );
        }
    }

    #[test]
    fn placeholders_are_blanked_to_the_character() {
        for (text, shown) in [
            ("a [b] c", "a     c"),
            ("[b]c", "   c"),
            ("[\u{e9}]c", "    c"),
            ("a [b", "a [b"),
            ("[a [b] c", "       c"),
            ("[a\n] b", "[a\n] b"),
        ] {
            assert_eq!(without_placeholders(text), shown, "{text}");
        }
    }

    #[test]
    fn money_keeps_its_currency() {
        for (source, text, claim) in [
            ("\u{20ac}500", "\u{a5}500", "500"),
            ("\u{20ac}500", "$500", "500"),
            ("500 items", "\u{20ac}500", "500"),
            ("500 items", "\u{20b9}500", "500"),
            ("500 items", "500 pounds", "500"),
            ("500 items", "500 dollars", "500"),
            ("500 items", "500 euros", "500"),
            ("2 lakh", "2 crore", "2 crore"),
            ("1 item", "1.0001 items", "1.0001"),
        ] {
            assert_eq!(claims(text, source), [claim], "{source} to {text}");
        }
        for (source, text) in [
            ("500 pounds", "\u{a3}500"),
            ("$500", "500 USD"),
            ("500 euros", "\u{20ac}500"),
            ("\u{20b9}500", "\u{20b9}500"),
            ("200,000 items", "2 lakh items"),
            ("20,000,000 items", "2 crore items"),
        ] {
            assert_eq!(
                claims(text, source),
                Vec::<String>::new(),
                "{source} to {text}"
            );
        }
    }

    #[test]
    fn an_initial_in_the_cv_does_not_show_the_language() {
        for cv in ["Anna R. Lopez, analyst", "Anna R. Lopez\nMaths, grade C"] {
            assert!(
                claims("I analysed the data in R", cv).contains(&"R".to_owned()),
                "{cv}"
            );
        }

        assert_eq!(claims("I wrote it in Go", "- Go the extra mile"), ["Go"]);
        assert!(claims("I wrote it in C", "Maths, grade C or above").contains(&"C".to_owned()));
        assert_eq!(
            claims("I wrote it in C#", "Skills: C#10"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_name_is_the_run_of_its_capitals() {
        // A single known word is no new name, and neighbours with a mark between them are two.
        assert_eq!(
            claims("I met Leeds, Savoy and Ritz", "Leeds"),
            ["Savoy", "Ritz"]
        );
        assert_eq!(claims("I met Ana. I am Ana", "Ana"), Vec::<String>::new());
        assert_eq!(
            claims("I like it and I'm here", "cook"),
            Vec::<String>::new()
        );
        assert_eq!(claims("I have a B plan", "cook"), Vec::<String>::new());
        // A month far from a year is no date.
        assert_eq!(
            claims("In May we served more, and 2021 was good", "2021"),
            ["May"]
        );
    }
}
