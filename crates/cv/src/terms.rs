//! Skills, tools, and qualifications from many professions, under every common spelling.

use crate::words::{key, phrases, tokens};
use std::collections::HashMap;
use std::sync::LazyLock;

/// What a term names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TermKind {
    /// A degree, certificate, licence, or registration.
    Qualification,
    /// Something a person can do.
    Skill,
    /// Software, a system, or a programming language.
    Tool,
}

/// How a term was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// As its usual name.
    Name,
    /// In other words.
    Words,
    /// As an abbreviation or a narrower name, such as `TIG` for welding.
    Short,
}

/// A known term found in a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoundTerm {
    /// Its usual name. Different spellings share it.
    pub name: &'static str,
    /// What it names.
    pub kind: TermKind,
    /// The form that all ways to write this spelling share: `bsc` for `BSc` and `B.Sc.`.
    pub spelling: &'static str,
    /// How it was written.
    pub form: Form,
    /// First byte in the text.
    pub start: usize,
    /// One past the last byte.
    pub end: usize,
}

/// One spelling of a term.
struct Spelling {
    name: &'static str,
    kind: TermKind,
    /// The exact characters needed, when capitals decide the meaning, as in `Go` or `IV`.
    exact: Option<&'static str>,
}

static TERMS: LazyLock<HashMap<String, Vec<Spelling>>> = LazyLock::new(|| {
    let mut terms: HashMap<String, Vec<Spelling>> = HashMap::new();
    for line in include_str!("terms.txt").lines() {
        let mut fields = line.split('|').map(str::trim);
        let kind = match fields.next() {
            Some("q") => TermKind::Qualification,
            Some("s") => TermKind::Skill,
            Some("t") => TermKind::Tool,
            _ => continue,
        };
        let spellings: Vec<&'static str> = fields.collect();
        let Some(first) = spellings.first() else {
            continue;
        };
        let name = first.trim_start_matches('=');
        // A name alone matches in any case, unless an exact spelling of it is listed.
        let has_exact_name = spellings.iter().skip(1).any(|spelling| {
            spelling
                .strip_prefix('=')
                .is_some_and(|exact| key(exact) == key(name))
        });
        for (index, spelling) in spellings.iter().enumerate() {
            let exact = spelling.strip_prefix('=');
            if index == 0 && exact.is_none() && has_exact_name {
                continue;
            }
            terms
                .entry(key(spelling.trim_start_matches('=')))
                .or_default()
                .push(Spelling { name, kind, exact });
        }
    }
    terms
});

/// Words that are also everyday words. At the start of a sentence their capital says nothing.
const EVERYDAY: &[&str] = &[
    "Go", "Excel", "Word", "Outlook", "Swift", "Rust", "Spring", "Lean", "Sage", "Epic", "React",
    "Node", "Spark", "Sketch", "Oracle", "Workday",
];

/// Finds the known terms in a text, in order, longest first where they overlap.
#[must_use]
pub fn find(text: &str) -> Vec<FoundTerm> {
    let tokens = tokens(text);
    let mut found: Vec<FoundTerm> = Vec::new();
    phrases(text, &tokens, |key, first, last| {
        let Some((key, spellings)) = TERMS.get_key_value(key) else {
            return;
        };
        let (start, end) = (tokens[first].start, tokens[last].end);
        let written = &text[start..end];
        for spelling in spellings {
            let fits = spelling.exact.is_none_or(|exact| {
                same_capitals(written, exact)
                    && (!EVERYDAY.contains(&exact) || !starts_sentence(text, start, end))
            });
            if fits {
                let is_name = *key == crate::words::key(spelling.name);
                found.push(FoundTerm {
                    name: spelling.name,
                    kind: spelling.kind,
                    spelling: key,
                    form: match spelling.exact {
                        _ if is_name => Form::Name,
                        Some(_) => Form::Short,
                        None => Form::Words,
                    },
                    start,
                    end,
                });
            }
        }
    });
    found.sort_by_key(|term| (term.start, std::cmp::Reverse(term.end)));
    let mut kept: Vec<FoundTerm> = Vec::new();
    for term in found {
        let covered = kept.last().is_some_and(|last| {
            term.end <= last.end && (term.start, term.end) != (last.start, last.end)
        });
        if !covered && !kept.contains(&term) {
            kept.push(term);
        }
    }
    kept
}

/// `BSc` is `B.Sc.` but not `bsc`; `HGV` is also `HGVs`.
fn same_capitals(written: &str, exact: &str) -> bool {
    let plain = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_alphanumeric() || "+#&".contains(*c))
            .collect()
    };
    let (written, exact) = (plain(written), plain(exact));
    written == exact || written.strip_suffix('s') == Some(&exact)
}

/// True when the word opens a sentence and more words follow, as in `Go the extra mile`.
fn starts_sentence(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start]
        .trim_end_matches([' ', '\t'])
        .chars()
        .next_back();
    let opens = before.is_none_or(|c| matches!(c, '\n' | '.' | '!' | '?' | '-' | '\u{2022}' | '*'));
    let after = text[end..].trim_start_matches([' ', '\t']).chars().next();
    opens && after.is_some_and(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<&'static str> {
        find(text).iter().map(|term| term.name).collect()
    }

    #[test]
    fn finds_every_common_spelling() {
        for (text, name) in [
            ("a B.Sc. in biology", "bachelor's degree"),
            ("Bachelor of Science in Biology", "bachelor's degree"),
            ("full Driver's License", "driving licence"),
            ("driving licences", "driving licence"),
            ("K8s clusters", "Kubernetes"),
            ("postgres", "PostgreSQL"),
            ("CI/CD pipelines", "CI/CD"),
            ("gave IV fluids", "intravenous therapy"),
            ("KS2 pupils", "key stage 2"),
            ("SQL", "SQL"),
            ("IFRS reporting", "IFRS"),
            ("worked with IFRS", "IFRS"),
            ("micro-services", "microservices"),
            ("18th Edition", "18th Edition"),
        ] {
            assert!(names(text).contains(&name), "{text}: {:?}", names(text));
        }
    }

    #[test]
    fn everyday_words_are_not_terms() {
        for text in [
            "Go the extra mile for guests",
            "We go above and beyond",
            "Excel in a busy team",
            "access to a word of advice",
            "it was sent to her pals",
            "the iv of spades",
            "React quickly to changes",
            "a rest after work",
            "one ring to rule them all",
        ] {
            assert_eq!(names(text), Vec::<&str>::new(), "{text}");
        }
        assert_eq!(names("Languages: Go, R, C"), ["Go", "R", "C"]);
        assert_eq!(names("Skills\nExcel\nWord"), ["Excel", "Microsoft Word"]);
    }

    #[test]
    fn the_longest_term_wins() {
        assert_eq!(names("18th Edition Wiring Regulations"), ["18th Edition"]);
        assert_eq!(names("Microsoft Excel"), ["Excel"]);
        assert_eq!(
            names("pediatric advanced life support"),
            ["paediatric life support"]
        );
    }

    #[test]
    fn every_line_of_the_list_is_well_formed() {
        let mut seen: HashMap<String, &str> = HashMap::new();
        for line in include_str!("terms.txt").lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('|').collect();
            assert!(["q", "s", "t"].contains(&fields[0]), "{line}");
            for spelling in &fields[1..] {
                assert_eq!(spelling.trim(), *spelling, "{line}");
                let words = tokens(spelling).len();
                assert!(
                    (1..=crate::words::MAX_TERM_WORDS).contains(&words),
                    "{line}"
                );
                if let Some(other) = seen.insert(key(spelling), fields[1]) {
                    assert_eq!(
                        other.trim_start_matches('='),
                        fields[1].trim_start_matches('='),
                        "{spelling} is listed twice"
                    );
                }
            }
        }
        assert!(TERMS.len() > 500);
    }
}
