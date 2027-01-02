//! Finding claims in a text that its sources do not support.
//!
//! This catches what has a recognisable form: numbers, dates, names, and known skills, tools,
//! and qualifications. It cannot catch a false claim made only of everyday words.

use jobhelm_cv::is_english_word;
use jobhelm_cv::terms::{self, TermKind};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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

    let source_words = words(&source);
    let source_set: HashSet<String> = source_words
        .iter()
        .map(|word| word.folded.clone())
        .collect();
    let covered = check_terms(&text, &source, &mut found);
    let text_words = words(&text);

    let source_dates: HashSet<(usize, u32)> = month_years(&source, &source_words)
        .iter()
        .map(|date| (date.month, date.year))
        .collect();
    let text_dates = month_years(&text, &text_words);
    for date in &text_dates {
        if !source_dates.contains(&(date.month, date.year)) {
            found.push((
                date.start,
                FactKind::Date,
                text[date.start..date.end].to_owned(),
            ));
        }
    }
    let dated = Spans::new(
        text_dates
            .iter()
            .map(|date| (date.start, date.end))
            .collect(),
    );

    let source_amounts = KnownAmounts::new(amounts(&source, &source_words));
    let text_amounts = amounts(&text, &text_words);
    for amount in &text_amounts {
        let in_source = source_amounts.say(amount);
        if !in_source && !covered.hold(amount.start) && !dated.hold(amount.start) {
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
    let counted = text_amounts.iter().map(|amount| (amount.start, amount.end));
    let counted = Spans::new(counted.collect());
    let phrases = Phrases::new(&source_words);

    for name in names(&text, &text_words) {
        let first = text_words.partition_point(|word| word.start < name.0);
        let end = text_words.partition_point(|word| word.start < name.1);
        let of_name = || {
            text_words[first..end]
                .iter()
                .filter(|word| word.folded != "of")
        };
        let is_explained = |word: &Word<'_>| {
            [&covered, &counted, &dated]
                .iter()
                .any(|spans| spans.hold(word.start))
        };
        if of_name().all(is_explained) {
            continue;
        }
        let written = &text[name.0..name.1];
        // "University of Leeds" is new when the CV has a University of York and lives in Leeds.
        let is_new = of_name().any(|word| !source_set.contains(&word.folded))
            || (of_name().count() > 1 && !phrases.have(&words(written)));
        if is_new {
            found.push((name.0, FactKind::Name, written.to_owned()));
        }
    }

    found.sort_by_key(|(start, _, _)| *start);
    let mut seen = HashSet::new();
    let source_lower = source.to_lowercase();
    found
        .into_iter()
        .filter(|(_, _, text)| seen.insert(text.to_lowercase()))
        .map(|(_, kind, text)| {
            let is_term = matches!(
                kind,
                FactKind::Qualification | FactKind::Tool | FactKind::Skill
            );
            let message = if is_term && is_quoted(&text, &source_lower) {
                format!(
                    "\"{text}\" may mean something else in your CV. Keep it only if it is true."
                )
            } else {
                format!("\"{text}\" is not in your CV. Keep it only if it is true.")
            };
            FactWarning {
                kind,
                text,
                message,
            }
        })
        .collect()
}

/// Adds the known skills, tools, and qualifications that the source does not show, and returns
/// where the text names any.
fn check_terms(text: &str, source: &str, found: &mut Vec<(usize, FactKind, String)>) -> Spans {
    let mut known = terms::find(source);
    let mut forms = HashSet::new();
    known.retain(|term| !term.doubtful && forms.insert((term.name, term.form)));
    let source_lower = source.to_lowercase();
    let mut quoted: HashMap<&str, bool> = HashMap::new();
    let mut covered: Vec<(usize, usize)> = Vec::new();
    for term in terms::find(text) {
        covered.push((term.start, term.end));
        let written = &text[term.start..term.end];
        // A needless warning costs a look, and a missed one can cost the job, so a claim that
        // says more than the source is not let through.
        let is_supported = known.iter().any(|other| other.shows(&term));
        // "Boston, MA" in the source is no degree, so letters like these need the word before
        // them to be the same too.
        let quote = if term.doubtful {
            let before = text[..term.start].trim_end();
            let word = before.split_whitespace().next_back();
            word.map_or("", |word| &text[before.len() - word.len()..term.end])
        } else {
            written
        };
        // These are most often something else in a source that does not show them: an initial, a
        // grade, or a verb.
        let is_quoted = !matches!(written, "C" | "R" | "Go")
            && !quote.is_empty()
            && *quoted
                .entry(quote)
                .or_insert_with(|| is_quoted(quote, &source_lower));
        if !is_supported && !is_quoted {
            let kind = match term.kind {
                TermKind::Qualification => FactKind::Qualification,
                TermKind::Tool => FactKind::Tool,
                TermKind::Skill => FactKind::Skill,
            };
            found.push((term.start, kind, written.to_owned()));
        }
    }

    Spans::new(covered)
}

/// True when the source, in small letters, has the same words in a row.
fn is_quoted(written: &str, source: &str) -> bool {
    let written = written.to_lowercase();
    // `R` is not in `R&D`, nor `C` in `C++`.
    let joins = |c: char| c.is_alphanumeric() || "&+#".contains(c);
    source.match_indices(&written).any(|(at, _)| {
        let before = source[..at].chars().next_back();
        let after = source[at + written.len()..].chars().next();
        !before.is_some_and(joins) && !after.is_some_and(joins)
    })
}

/// Places in a text, for asking whether one of them holds a position.
struct Spans(Vec<(usize, usize)>);

impl Spans {
    fn new(mut spans: Vec<(usize, usize)>) -> Self {
        spans.sort_unstable();
        // Places that overlap become one, so that only the last one before a position matters.
        spans.dedup_by(|next, last| {
            let overlaps = next.0 < last.1;
            if overlaps {
                last.1 = last.1.max(next.1);
            }
            overlaps
        });
        Self(spans)
    }

    fn hold(&self, position: usize) -> bool {
        let after = self.0.partition_point(|(from, _)| *from <= position);
        after
            .checked_sub(1)
            .is_some_and(|at| position < self.0[at].1)
    }
}

/// The words of the source, by where each one stands.
struct Phrases<'a> {
    words: &'a [Word<'a>],
    places: HashMap<&'a str, Vec<usize>>,
}

impl<'a> Phrases<'a> {
    fn new(words: &'a [Word<'a>]) -> Self {
        let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
        for (index, word) in words.iter().enumerate() {
            places.entry(&word.folded).or_default().push(index);
        }
        Self { words, places }
    }

    /// True when the source has these words in a row, whatever stands between them.
    fn have(&self, phrase: &[Word<'_>]) -> bool {
        // The rarest word leaves the fewest places to look at.
        let rarest = phrase
            .iter()
            .enumerate()
            .map(|(at, word)| (at, self.places.get(word.folded.as_str())))
            .min_by_key(|(_, places)| places.map_or(0, Vec::len));
        let Some((at, Some(places))) = rarest else {
            return false;
        };
        places.iter().any(|place| {
            place
                .checked_sub(at)
                .and_then(|first| self.words.get(first..first + phrase.len()))
                .is_some_and(|words| {
                    words
                        .iter()
                        .zip(phrase)
                        .all(|(one, other)| one.folded == other.folded)
                })
        })
    }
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
            // Nothing else on this line can end either.
            out.push_str(line);
            rest = &from[line.len()..];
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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

/// The amounts of the source, each once, by their value.
struct KnownAmounts(Vec<Amount>);

impl KnownAmounts {
    fn new(mut amounts: Vec<Amount>) -> Self {
        let mut seen = HashSet::new();
        amounts.retain(|amount| seen.insert((amount.value.to_bits(), amount.unit)));
        amounts.sort_by(|a, b| a.value.total_cmp(&b.value));
        Self(amounts)
    }

    fn say(&self, amount: &Amount) -> bool {
        // A little more than the difference that `says` lets pass.
        let least = amount.value - 2e-6 * amount.value.abs().max(1.0);
        let most = amount.value + 2e-6 * amount.value.abs().max(1.0);
        let from = self.0.partition_point(|other| other.value < least);
        self.0[from..]
            .iter()
            .take_while(|other| other.value <= most)
            .any(|other| other.says(amount))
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
        let after: String = text[end..]
            .trim_start()
            .chars()
            .take("per cent".len())
            .flat_map(char::to_lowercase)
            .collect();
        let follows = |names: &[&str]| names.iter().any(|name| after.starts_with(name));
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
    fn letters_that_mean_something_else_in_the_cv_are_flagged() {
        for (cv, text, words) in [
            ("Ana Ruiz, Boston, MA", "I hold an MA.", "MA"),
            ("Ana Ruiz, Baltimore, MD", "I am an MD.", "MD"),
            ("Little Rock, AR 72201", "I know AR well.", "AR"),
            ("AP Biology teacher", "I did AP for two years.", "AP"),
        ] {
            let warnings = check_facts(text, &[cv]);
            let warning = warnings.iter().find(|warning| warning.text == words);
            let message = warning.map(|warning| warning.message.as_str());
            assert!(
                message.is_some_and(|message| message.contains("may mean something else")),
                "{cv}: {text}: {warnings:?}"
            );
        }
        for (cv, text) in [
            ("Ana Ruiz, Boston, MA", "I live in Boston, MA."),
            ("M.A. History, Leeds", "I have an M.A. in History."),
        ] {
            assert_eq!(check_facts(text, &[cv]), [], "{cv}: {text}");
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

    /// Drafts quote postings, which come from strangers. The time once grew with the square of the
    /// length. Now each takes a fraction of a second in a debug build, far from the limit.
    #[test]
    fn a_text_that_repeats_itself_does_not_hang() {
        for piece in [
            "C++ ",
            "MBA ",
            "1 ",
            "1-",
            "$1 \u{20ac}1 ",
            "[",
            "[a] ",
            "Jan 2019 ",
            "Acme is ",
            "Ab1 Cd2 ",
            "Google Leeds ",
            "5 million ",
        ] {
            let text: String = piece.chars().cycle().take(60_000).collect();
            for (text, source) in [
                (text.as_str(), "I cook"),
                ("I know C++", &text),
                (&text, &text),
            ] {
                let start = std::time::Instant::now();
                let _ = check_facts(text, &[source]);
                let time = start.elapsed();
                assert!(
                    time < std::time::Duration::from_secs(15),
                    "{piece:?}: {time:?}"
                );
            }
        }
    }

    #[test]
    fn places_hold_their_own_positions() {
        let spans = Spans::new(vec![(5, 9), (0, 2), (6, 7), (9, 10)]);
        let held: Vec<usize> = (0..12).filter(|at| spans.hold(*at)).collect();
        assert_eq!(held, [0, 1, 5, 6, 7, 8, 9]);
        assert!(!Spans::new(vec![]).hold(0));
    }

    #[test]
    fn a_name_is_looked_up_by_its_rarest_word() {
        let source = words("of Leeds and University of York, and of Hull");
        let phrases = Phrases::new(&source);
        for there in ["University of York", "of Hull", "of Leeds", "York"] {
            assert!(phrases.have(&words(there)), "{there}");
        }
        for not in [
            "University of Leeds",
            "York Hull",
            "Hull and",
            "Bath",
            "and Leeds",
        ] {
            assert!(!phrases.have(&words(not)), "{not}");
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
