//! Finding claims in a text that its sources do not support.
//!
//! This catches what has a recognisable form: numbers, dates, names, and known skills, tools,
//! and qualifications. It cannot catch a false claim made only of everyday words.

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
        if !is_supported && !is_quoted(written, &source) {
            let kind = match term.kind {
                TermKind::Qualification => FactKind::Qualification,
                TermKind::Tool => FactKind::Tool,
                TermKind::Skill => FactKind::Skill,
            };
            found.push((term.start, kind, written.to_owned()));
        }
    }

    let numbers: HashSet<String> = source_words.iter().flat_map(Word::numbers).collect();
    let text_words = words(&text);
    let mut name: Option<(usize, usize)> = None;
    for (index, word) in text_words.iter().enumerate() {
        let is_covered = covered
            .iter()
            .any(|(start, end)| (*start..*end).contains(&word.start));
        let values = word.numbers();
        if !values.is_empty() {
            if !is_covered && !values.iter().any(|value| numbers.contains(value)) {
                let kind = if word.is_year() {
                    FactKind::Date
                } else {
                    FactKind::Number
                };
                found.push((word.start, kind, word.text.to_owned()));
            }
            continue;
        }
        let dated = text_words.get(index + 1).is_some_and(Word::is_year);
        if let Some(month) = word.month().filter(|_| dated) {
            let in_source = source_words
                .iter()
                .any(|other| other.month() == Some(month));
            if !in_source {
                found.push((word.start, FactKind::Date, word.text.to_owned()));
            }
            continue;
        }
        if is_covered || source_set.contains(&word.folded) || !word.is_name(&text) {
            continue;
        }
        // Neighbours make one name: "Northfield General".
        match &mut name {
            Some((_, end)) if text[*end..word.start].chars().all(|c| c == ' ') => *end = word.end(),
            _ => {
                if let Some((start, end)) = name.replace((word.start, word.end())) {
                    found.push((start, FactKind::Name, text[start..end].to_owned()));
                }
            }
        }
    }
    if let Some((start, end)) = name {
        found.push((start, FactKind::Name, text[start..end].to_owned()));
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

/// Blanks out `[placeholders]`, which the user fills in, and keeps every position.
fn without_placeholders(text: &str) -> String {
    let mut inside = false;
    text.chars()
        .flat_map(|c| {
            inside |= c == '[';
            let blank = inside;
            inside &= c != ']';
            let (shown, count) = if blank { (' ', c.len_utf8()) } else { (c, 1) };
            std::iter::repeat_n(shown, count)
        })
        .collect()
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

impl Word<'_> {
    fn end(&self) -> usize {
        self.start + self.text.len()
    }

    /// The number the word is, in each way it may be written: `340k` is 340 and 340000.
    fn numbers(&self) -> Vec<String> {
        if let Some((_, value)) = NUMBER_WORDS
            .iter()
            .find(|(name, _)| *name == self.folded || self.folded.strip_suffix('s') == Some(name))
        {
            return vec![value.to_string()];
        }
        let digits: String = self
            .folded
            .chars()
            .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ','))
            .filter(|c| *c != ',')
            .collect();
        if !digits.starts_with(|c: char| c.is_ascii_digit()) {
            return Vec::new();
        }
        let plain = digits
            .strip_suffix(".0")
            .unwrap_or(&digits)
            .trim_end_matches('.')
            .to_owned();
        let larger = match self.folded.trim_start_matches(|c: char| !c.is_alphabetic()) {
            "k" => Some(1_000.0),
            "m" | "mn" => Some(1_000_000.0),
            _ => None,
        };
        let expanded = larger
            .zip(plain.parse::<f64>().ok())
            .map(|(factor, value)| format!("{:.0}", factor * value));
        std::iter::once(plain).chain(expanded).collect()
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
        let mut letters = self.text.chars();
        let Some(first) = letters.next() else {
            return false;
        };
        if letters.clone().any(char::is_uppercase) {
            return true;
        }
        let before = text[..self.start].trim_end().chars().next_back();
        let opens = before.is_none_or(|c| {
            matches!(
                c,
                '.' | '!' | '?' | ':' | '-' | '\u{2022}' | '"' | '\u{201c}'
            )
        }) || text[..self.start].trim_end_matches(' ').ends_with('\n');
        first.is_uppercase() && letters.next().is_some() && !opens && !self.folded.starts_with("i'")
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
            ("Joined in April 2021.", FactKind::Date, "April"),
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
}
