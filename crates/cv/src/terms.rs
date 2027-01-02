//! Skills, tools, and qualifications from many professions, under every common spelling.
//!
//! A general name and its narrower forms share a group, and only count in one direction: see
//! [`FoundTerm::shows`]. `terms.txt` says how the list is written.

use crate::dictionary::is_common;
use crate::review::FIELDS;
use crate::words::{Token, fold, key, phrases, tokens};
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

/// A known term found in a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoundTerm {
    /// The general name of its group, such as `welding`.
    pub name: &'static str,
    /// What was named exactly, whatever its spelling: `MIG` for `MIG welding`, and the same as
    /// `name` for the general thing.
    pub form: &'static str,
    /// What it names.
    pub kind: TermKind,
    /// A broad word, such as "leadership" or "audit", which is a skill only in some places. A
    /// narrower form, such as "internal audit", is not broad.
    pub broad: bool,
    /// Written in short letters that are often something else, such as `AR` or `BA`, with nothing
    /// around them that settles it. It may be the term, and proves nothing.
    pub doubtful: bool,
    /// A language that people speak.
    pub is_language: bool,
    /// First byte in the text.
    pub start: usize,
    /// One past the last byte.
    pub end: usize,
}

impl FoundTerm {
    /// True when someone who has this has what `asked` names.
    ///
    /// A narrower form shows the general one: an MBA is a master's degree. Nothing else counts.
    /// A master's degree does not show an MBA, and neither does an `MSc`.
    #[must_use]
    pub fn shows(&self, asked: &Self) -> bool {
        self.name == asked.name && (asked.form == asked.name || asked.form == self.form)
    }
}

/// One spelling of a term.
struct Spelling {
    name: &'static str,
    form: &'static str,
    written: &'static str,
    kind: TermKind,
    broad: bool,
    /// The exact characters needed, when capitals decide the meaning, as in `Go` or `IV`.
    exact: Option<&'static str>,
    doubtful: bool,
    is_language: bool,
}

static TERMS: LazyLock<HashMap<String, Vec<Spelling>>> = LazyLock::new(|| {
    let mut terms: HashMap<String, Vec<Spelling>> = HashMap::new();
    for line in include_str!("terms.txt").lines() {
        let mut fields = line.split('|').map(str::trim);
        let mark = fields.next().unwrap_or_default();
        let broad = mark.ends_with('~');
        let kind = match mark.trim_end_matches('~') {
            "q" => TermKind::Qualification,
            "s" | "l" => TermKind::Skill,
            "t" => TermKind::Tool,
            _ => continue,
        };
        let mut name = None;
        for spellings in fields {
            let spellings: Vec<&'static str> = spellings.split(',').map(str::trim).collect();
            let form = spellings[0].trim_start_matches(['=', '?']);
            let name = *name.get_or_insert(form);
            // A form alone matches in any case, unless an exact spelling of it is listed.
            let has_exact = spellings.iter().skip(1).any(|spelling| {
                spelling
                    .strip_prefix('=')
                    .is_some_and(|exact| key(exact) == key(form))
            });
            for (index, spelling) in spellings.iter().enumerate() {
                let exact = spelling.strip_prefix(['=', '?']);
                if index == 0 && exact.is_none() && has_exact {
                    continue;
                }
                terms
                    .entry(key(spelling.trim_start_matches(['=', '?'])))
                    .or_default()
                    .push(Spelling {
                        name,
                        form,
                        written: spelling.trim_start_matches(['=', '?']),
                        kind,
                        broad: broad && form == name,
                        exact,
                        doubtful: spelling.starts_with('?'),
                        is_language: mark.starts_with('l'),
                    });
            }
        }
    }
    terms
});

/// Every way to write each term, by its general name, with the form it stands for.
static SPELLINGS: LazyLock<HashMap<&'static str, Vec<(&'static str, &'static str)>>> =
    LazyLock::new(|| {
        let mut all: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
        for spelling in TERMS.values().flatten() {
            let spellings = all.entry(spelling.name).or_default();
            spellings.push((spelling.form, spelling.written));
        }
        all
    });

/// The ways to write a term and its narrower forms, each with the form it stands for.
pub(crate) fn spellings(name: &str) -> &'static [(&'static str, &'static str)] {
    SPELLINGS.get(name).map_or(&[], Vec::as_slice)
}

/// True for the name of a language that people speak.
pub(crate) fn names_a_language(word: &str) -> bool {
    TERMS
        .get(&key(word))
        .is_some_and(|spellings| spellings.iter().any(|spelling| spelling.is_language))
}

/// Words that are also everyday words. At the start of a sentence their capital says nothing.
const EVERYDAY: &[&str] = &[
    "Go",
    "Excel",
    "Word",
    "Outlook",
    "Swift",
    "Rust",
    "Spring",
    "Lean",
    "Sage",
    "Epic",
    "React",
    "Node",
    "Spark",
    "Sketch",
    "Oracle",
    "Workday",
    "Slack",
    "Zoom",
    "Notion",
    "Greenhouse",
    "Lever",
    "Maya",
    "Unity",
    "Gong",
    "Avid",
    "Braze",
    "Iterable",
    "Framer",
    "Hive",
    "Presto",
    "Bash",
    "Flask",
    "Helm",
    "Postman",
    "Playwright",
    "Cypress",
    "Cadence",
    "Relativity",
    "Confluence",
    "Rhino",
    "Blender",
    "Amplitude",
    "Gusto",
    "Concur",
    "Hyperion",
    "Prometheus",
    "Cassandra",
    "Athena",
    "Ironclad",
    "Procreate",
    "Ashby",
    "Looker",
    "Polish",
];

/// Finds the known terms in a text, in order, longest first where they overlap.
#[must_use]
pub fn find(text: &str) -> Vec<FoundTerm> {
    let tokens = tokens(text);
    let mut found: Vec<FoundTerm> = Vec::new();
    phrases(text, &tokens, |key, first, last| {
        let Some(spellings) = TERMS.get(key) else {
            return;
        };
        let (start, end) = (tokens[first].start, tokens[last].end);
        let written = &text[start..end];
        for spelling in spellings {
            let fits = spelling.exact.is_none_or(|exact| {
                same_capitals(written, exact)
                    && !(spelling.doubtful
                        && text[end..]
                            .trim_start()
                            .starts_with(|c: char| c.is_ascii_digit()))
                    && (exact != "Spring" || !is_season(text, &tokens, first))
                    && (!EVERYDAY.contains(&exact)
                        || !text[end..].starts_with('-') && !is_everyday(text, start, end))
                    && (exact.len() > 1 || is_language(text, &tokens, first))
            });
            if fits {
                found.push(FoundTerm {
                    name: spelling.name,
                    form: spelling.form,
                    kind: spelling.kind,
                    broad: spelling.broad,
                    doubtful: spelling.doubtful
                        && !written.contains('.')
                        && !is_degree(text, &tokens, first),
                    is_language: spelling.is_language,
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
        // The same term can only have been kept among the last ones, which start where it does.
        let mut here = kept.iter().rev().take_while(|one| one.start == term.start);
        if !covered && !here.any(|one| *one == term) {
            kept.push(term);
        }
    }
    kept
}

/// `BSc` is `B.Sc.` but not `bsc`; `HGV` is also `HGVs`.
fn same_capitals(written: &str, exact: &str) -> bool {
    // "The three C's" and "Go-To-Market" name no language.
    if exact.chars().count() <= 2 && written.contains(['\'', '\u{2019}']) {
        return false;
    }
    let plain = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_alphanumeric() || "+#&".contains(*c))
            .collect()
    };
    // `M.S.` is a degree, and `MS` is also a place, an illness, and a company.
    if exact.contains('.') && !written.contains('.') {
        return false;
    }
    let (written, exact) = (plain(written), plain(exact));
    written == exact || written.strip_suffix('s') == Some(&exact)
}

/// True when the word opens a sentence and is most likely an everyday word there, as in `Go the
/// extra mile`. In `Excel and Word`, `React Developer`, and `Excel skills` it is the tool.
fn is_everyday(text: &str, start: usize, end: usize) -> bool {
    const SMALL: &[&str] = &[
        "The", "A", "An", "To", "For", "In", "On", "At", "With", "Into", "Out", "Up", "Above",
        "Beyond", "Your", "Our", "From", "By", "Of", "Live", "Back", "Home",
    ];
    /// What people write after the name of a tool.
    const ABOUT_A_TOOL: &[&str] = &[
        "skill",
        "skills",
        "spreadsheet",
        "spreadsheets",
        "macros",
        "formulas",
        "knowledge",
        "experience",
        "developer",
        "engineer",
        "programming",
        "certified",
        "certification",
        "admin",
        "administrator",
        "administration",
        "dashboards",
        "language",
        "speaker",
        "speakers",
        "speaking",
        "translator",
        "interpreter",
        "native",
        "fluent",
        "conversational",
        "basic",
        "beginner",
        "intermediate",
        "advanced",
    ];
    let before = text[..start]
        .trim_end_matches([' ', '\t'])
        .chars()
        .next_back();
    let opens = before.is_none_or(|c| matches!(c, '\n' | '.' | '!' | '?' | '-' | '\u{2022}' | '*'));
    let after = text[end..].trim_start_matches([' ', '\t']);
    if !opens || !after.starts_with(char::is_alphanumeric) {
        return false;
    }
    let mut words = after
        .split([' ', '\t'])
        .map(|word| word.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '#' && c != '+'));
    let is_name = |word: &str| {
        word.starts_with(char::is_uppercase) && !SMALL.contains(&word)
            || TERMS.contains_key(key(word).as_str())
    };
    let next = words.next().unwrap_or_default();
    let names_a_tool = match next {
        // "Go and meet customers" is no list of tools.
        "and" | "or" => words
            .next()
            .is_some_and(|word| is_name(word) || matches!(word, "other" | "similar")),
        _ => next.starts_with(char::is_uppercase) && is_name(next) || ABOUT_A_TOOL.contains(&next),
    };
    !names_a_tool
}

/// True when "Spring" is the time of the year, as in "Intern, Acme, Spring 2021".
fn is_season(text: &str, tokens: &[Token], index: usize) -> bool {
    let near = Nearby::new(text, tokens, index);
    let next = near.word(1).unwrap_or_default();
    let is_year = next.len() == 4
        && (next.starts_with("19") || next.starts_with("20"))
        && next.bytes().all(|byte| byte.is_ascii_digit());
    is_year
        || matches!(
            fold(next).as_str(),
            "autumn" | "break" | "fall" | "of" | "season" | "semester" | "summer" | "term"
        )
}

/// True when `BS`, `BA`, `MA`, or `MS` is a degree without a doubt: its subject follows, as in
/// "BA History". A British Standard, a business analyst, and a state are written the same way.
fn is_degree(text: &str, tokens: &[Token], index: usize) -> bool {
    let near = Nearby::new(text, tokens, index);
    let word = |steps: isize| near.word(steps).unwrap_or_default();
    if !matches!(word(0), "BS" | "BA" | "MA" | "MS") {
        return false;
    }
    // "Senior BA Finance" is a job.
    let previous = word(-1);
    let opens = previous.is_empty()
        || near.gap(-1) != " "
        || matches!(fold(previous).as_str(), "a" | "an")
        || previous.bytes().all(|byte| byte.is_ascii_digit());
    let is_field = |from: isize| {
        (1..=3).any(|count| {
            let words: Vec<&str> = (from..from + count).map(word).collect();
            FIELDS.contains(&fold(&words.join(" ")).as_str())
        })
    };
    let next = fold(word(1));
    let is_named = matches!(
        next.as_str(),
        "degree" | "degrees" | "hons" | "honours" | "honors"
    );
    opens && (is_named || is_field(1) || next == "in" && is_field(2))
}

/// True when a single letter, `C` or `R`, can be the language: not a grade or a class, not
/// an initial in a name, and not a part of something else, such as `C-suite` and `20 °C`.
fn is_language(text: &str, tokens: &[Token], index: usize) -> bool {
    let letter = Nearby::new(text, tokens, index);
    !letter.is_part_of_something() && !letter.is_grade() && !letter.is_initial()
}

/// What `C` or `R` can belong to when they name a grade, a group, or a thing.
const LETTERED: &[&str] = &[
    "annex",
    "appendix",
    "band",
    "block",
    "building",
    "cat",
    "category",
    "class",
    "division",
    "form",
    "gate",
    "grade",
    "group",
    "hep",
    "hepatitis",
    "level",
    "licence",
    "license",
    "option",
    "part",
    "permit",
    "phase",
    "plan",
    "room",
    "schedule",
    "section",
    "series",
    "stage",
    "tier",
    "type",
    "unit",
    "visa",
    "vitamin",
    "wing",
    "zone",
];
/// Words that make the letters after them grades, a few words on.
const GRADED: &[&str] = &["gcse", "gcses", "igcse", "igcses", "grade", "grades"];
/// School subjects, which a grade follows.
const SUBJECTS: &[&str] = &[
    "art",
    "biology",
    "chemistry",
    "economics",
    "english",
    "french",
    "geography",
    "german",
    "history",
    "literature",
    "math",
    "mathematics",
    "maths",
    "music",
    "physics",
    "psychology",
    "religion",
    "science",
    "sociology",
    "spanish",
];

/// A letter or a short word, and the words of its line around it.
struct Nearby<'a> {
    text: &'a str,
    tokens: &'a [Token],
    index: usize,
    /// Where its line starts and ends.
    line: (usize, usize),
}

impl<'a> Nearby<'a> {
    fn new(text: &'a str, tokens: &'a [Token], index: usize) -> Self {
        // Only the words nearby matter, and a line can be as long as the text.
        const NEAR: usize = 200;
        let token = &tokens[index];
        let before = text[..token.start].bytes().rev().take(NEAR);
        let after = text[token.end..].bytes().take(NEAR);
        let mut from = token.start - before.take_while(|&byte| byte != b'\n').count();
        let mut to = token.end + after.take_while(|&byte| byte != b'\n').count();
        while !text.is_char_boundary(from) {
            from += 1;
        }
        while !text.is_char_boundary(to) {
            to -= 1;
        }
        Self {
            text,
            tokens,
            index,
            line: (from, to),
        }
    }

    /// The word some steps away in the same line.
    fn word(&self, steps: isize) -> Option<&'a str> {
        let token = self.tokens.get(self.index.checked_add_signed(steps)?)?;
        (token.start >= self.line.0 && token.end <= self.line.1)
            .then(|| &self.text[token.start..token.end])
    }

    /// What stands between that word and the next.
    fn gap(&self, steps: isize) -> &'a str {
        let at = |steps: isize| self.tokens.get(self.index.checked_add_signed(steps)?);
        at(steps)
            .zip(at(steps + 1))
            .map_or("", |(one, next)| &self.text[one.end..next.start])
    }

    fn before(&self) -> &'a str {
        &self.text[..self.tokens[self.index].start]
    }

    fn after(&self) -> &'a str {
        &self.text[self.tokens[self.index].end..]
    }

    /// "20 °C", "180 C", "C/O", "Microsoft(R)", "C-suite".
    fn is_part_of_something(&self) -> bool {
        let (before, after) = (self.before(), self.after());
        let is_sign = before
            .strip_suffix('(')
            .is_some_and(|before| before.ends_with(char::is_alphanumeric))
            && after.starts_with(')');
        let is_degree = before.ends_with('\u{b0}')
            || self.gap(-1) == " "
                && self
                    .word(-1)
                    .is_some_and(|word| word.bytes().all(|byte| byte.is_ascii_digit()));
        let is_first_part = after.starts_with(['-', '\u{2011}'])
            && self.gap(0).chars().count() == 1
            && self.word(1).is_some_and(|word| {
                word.starts_with(char::is_lowercase)
                    && !["based", "code", "language", "like", "programming"].contains(&word)
            });
        is_sign || is_degree || is_first_part || after.starts_with("/O")
    }

    /// "grade C", "category C", "grades A to C", "C or above", "GCSE: English B, Maths C".
    fn is_grade(&self) -> bool {
        let is_other_grade = |word: &str| matches!(word, "A" | "B" | "D" | "E" | "F");
        let folded = |steps: isize| self.word(steps).map_or_default(fold);
        let listed = |list: &[&str], word: &str| {
            list.contains(&word)
                || word
                    .strip_suffix('s')
                    .is_some_and(|word| list.contains(&word))
        };
        let near = self.gap(-1).chars().all(|c| " -:(\u{2013}".contains(c));
        let previous = folded(-1);
        if near
            && (listed(LETTERED, &previous)
                || self.word(0) == Some("C") && listed(SUBJECTS, &previous))
        {
            return true;
        }
        let next = (folded(1), folded(2));
        let sets_a_level = matches!(next.0.as_str(), "or" | "and")
            && matches!(
                next.1.as_str(),
                "above" | "better" | "higher" | "equivalent" | "over"
            )
            || matches!(next.0.as_str(), "grade" | "grades")
            || next.0 == "in" && listed(SUBJECTS, &next.1);
        if sets_a_level
            || self.gap(0).contains(',') && matches!(self.word(1), Some("A" | "B" | "E" | "F"))
        {
            return true;
        }
        // "A, B or C", and not "A C developer".
        let joined = self.gap(-1).trim();
        let step = if matches!(previous.as_str(), "and" | "or" | "to") {
            -2
        } else {
            -1
        };
        let other = self.word(step).unwrap_or_default();
        if is_other_grade(other) && (other != "A" || step == -2 || !joined.is_empty()) {
            return true;
        }
        (-8..0)
            .rev()
            .take_while(|&steps| !self.gap(steps).contains(['.', ';']))
            .any(|steps| GRADED.contains(&folded(steps).as_str()))
    }

    /// "Anna R. Lopez", "R. Lopez", "J. R. Lopez", "Lopez, R., 2019".
    fn is_initial(&self) -> bool {
        let is_initial = |word: &str| word.len() == 1 && word.starts_with(char::is_uppercase);
        let is_name = |word: &&str| {
            word.len() > 1
                && word.starts_with(char::is_uppercase)
                && !TERMS.contains_key(key(word).as_str())
        };
        let dotted = self.after().starts_with('.');
        if self.after().starts_with(".,")
            || dotted && self.gap(-1) == ". " && self.word(-1).is_some_and(is_initial)
            || self.gap(0) == ". "
                && self.gap(1).starts_with('.')
                && self.word(1).is_some_and(is_initial)
        {
            return true;
        }
        let Some(next) = self
            .word(1)
            .filter(is_name)
            .filter(|_| matches!(self.gap(0), " " | ". "))
        else {
            return false;
        };
        let previous = self
            .word(-1)
            .filter(is_name)
            .filter(|_| self.gap(-1) == " ");
        let Some(previous) = previous else {
            return dotted && !is_common(&fold(next));
        };
        // "Mark R. Young" has only everyday words, and is a line of its own.
        let (from, to) = self.line;
        let stands_alone = dotted
            && self.text[from..to]
                .split_whitespace()
                .all(|word| word.starts_with(char::is_uppercase))
            && self.text[from..to].split_whitespace().count() <= 4;
        stands_alone || !is_common(&fold(previous)) || !is_common(&fold(next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<&'static str> {
        let found = find(text);
        let clear = found.iter().filter(|term| !term.doubtful);
        clear.map(|term| term.name).collect()
    }

    /// True when a text with `has` shows `asked`.
    fn shows(has: &str, asked: &str) -> bool {
        let (has_terms, asked_terms) = (find(has), find(asked));
        assert_eq!(asked_terms.len(), 1, "{asked}: {asked_terms:?}");
        has_terms.iter().any(|term| term.shows(&asked_terms[0]))
    }

    /// The general thing, and a narrower one.
    const NARROWER: &[(&str, &str)] = &[
        ("master's degree", "MBA"),
        ("master's degree", "MSc"),
        ("bachelor's degree", "BSc"),
        ("bachelor's degree", "LLB"),
        ("bachelor's degree", "BSN"),
        ("doctorate", "PhD"),
        ("HGV licence", "HGV Class 1"),
        ("HGV licence", "HGV Class 2"),
        ("CDL", "CDL Class A"),
        ("driving licence", "full UK driving licence"),
        ("TEFL", "CELTA"),
        ("TEFL", "DELTA"),
        ("welding", "MIG welding"),
        ("welding", "TIG"),
        ("sign language", "BSL"),
        ("sign language", "ASL"),
        ("OSHA certification", "OSHA 10"),
        ("OSHA certification", "OSHA 30"),
        ("Ruby scripts", "Ruby on Rails"),
        ("machining", "CNC machining"),
        ("cannulation", "IV cannulation"),
        ("troubleshooting", "electrical fault finding"),
        ("forecasting", "financial forecasting"),
        (".NET", "ASP.NET"),
        ("advanced life support", "ACLS"),
        ("DBS check", "enhanced DBS"),
        ("special needs", "SEN"),
        ("first aid", "first aid at work"),
        ("security clearance", "top secret clearance"),
        ("CompTIA", "Security+"),
        ("PRINCE2", "PRINCE2 Practitioner"),
        ("SHRM", "SHRM-CP"),
        ("Six Sigma", "Six Sigma Black Belt"),
        ("electrician's licence", "journeyman electrician"),
        ("nurse practitioner licence", "PMHNP"),
        ("food safety", "HACCP"),
        ("audit", "internal audit"),
        ("recruitment", "talent acquisition"),
        ("compliance", "regulatory compliance"),
        ("Spark", "PySpark"),
        ("Spring", "Spring Boot"),
        ("GIS", "ArcGIS"),
        ("GIS", "QGIS"),
        ("PCR", "qPCR"),
        ("chromatography", "HPLC"),
        ("psychotherapy", "CBT"),
        ("statistics", "statistical modelling"),
        ("dementia", "dementia care"),
        ("leadership", "team leadership"),
        ("FMEA", "PFMEA"),
        ("data protection", "GDPR"),
        ("Google Workspace", "Google Sheets"),
    ];

    #[test]
    fn a_narrower_form_shows_the_general_one_and_not_the_other_way_round() {
        for (general, narrower) in NARROWER {
            if *narrower == "SEN" {
                // The same thing in short.
                assert!(shows(general, narrower) && shows(narrower, general));
                continue;
            }
            assert!(shows(narrower, general), "{narrower} shows {general}");
            assert!(
                !shows(general, narrower),
                "{general} does not show {narrower}"
            );
        }
    }

    #[test]
    fn narrower_forms_do_not_stand_in_for_each_other() {
        for (one, other) in [
            ("MSc Finance", "MBA"),
            ("BA History", "BSc"),
            ("HGV Class 2", "HGV Class 1"),
            ("CELTA", "DELTA"),
            ("TIG", "MIG"),
            ("ASL", "BSL"),
            ("OSHA 10", "OSHA 30"),
            ("secret clearance", "top secret clearance"),
            ("ArcGIS", "QGIS"),
            ("Certified Scrum Master", "PSM"),
            ("Security+", "Network+"),
            ("CDL Class B", "CDL Class A"),
            ("FNP", "PMHNP"),
            ("PySpark", "MySQL"),
        ] {
            assert!(!shows(one, other), "{one} does not show {other}");
            assert!(!shows(other, one), "{other} does not show {one}");
        }
    }

    #[test]
    fn different_things_are_in_different_groups() {
        for (one, other) in [
            ("network security", "cyber security"),
            ("network security", "information security"),
            ("Operated a forklift", "forklift licence"),
            ("GED", "high school diploma"),
            ("board eligible", "board certified"),
            ("LMHC", "LPC"),
            ("LCSW", "LICSW"),
            ("PHR", "SPHR"),
            ("Series 63", "Series 66"),
            ("Looker", "Looker Studio"),
            ("Verilog", "SystemVerilog"),
            ("SEN", "SENCO"),
            ("CRM", "Salesforce"),
            ("dental nursing", "dental assisting"),
            ("field marketing", "event marketing"),
            ("fraud prevention", "fraud detection"),
        ] {
            assert!(!shows(one, other), "{one} does not show {other}");
            assert!(!shows(other, one), "{other} does not show {one}");
        }
    }

    #[test]
    fn two_spellings_of_one_thing_stand_for_each_other() {
        for (one, other) in [
            ("B.Sc.", "BSc"),
            ("Bachelor of Science", "BSc"),
            ("MBA", "Master of Business Administration"),
            ("K8s", "Kubernetes"),
            ("driver's license", "driving licence"),
            ("MIG", "MIG welding"),
            ("phlebotomy", "blood draw"),
            ("venipuncture", "venepuncture"),
            ("EHR", "electronic patient records"),
            ("RN", "registered nurse"),
            ("CBT", "cognitive behavioral therapy"),
            ("SEO", "search engine optimization"),
            ("stock control", "inventory management"),
            ("IV therapy", "IV fluids"),
        ] {
            assert!(shows(one, other) && shows(other, one), "{one} and {other}");
        }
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
            ("gave IV fluids", "intravenous"),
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
            "the three C's of credit",
            "our Go-To-Market plan",
            "based in Jackson, MS",
            "lives in MA",
        ] {
            assert_eq!(names(text), Vec::<&str>::new(), "{text}");
        }
        assert_eq!(names("Languages: Go, R, C"), ["Go", "R", "C"]);
        assert_eq!(names("Skills\nExcel\nWord"), ["Excel", "Microsoft Word"]);
    }

    #[test]
    fn short_degrees_need_words_that_make_them_one() {
        for text in [
            "BA, University of Leeds",
            "BA/BS required",
            "Contract BA in Payments",
            "BA in London, Acme Bank",
            "Senior BA Finance",
            "MD in Acme Foods",
            "MD from 2015 to 2019",
            "MD required",
            "Little Rock, AR 72201",
            "Installed fire alarms to BS 5839",
            "Fitted cables to BS EN 1090",
            "Senior BA",
            "Senior BA, Acme Bank",
            "Worked as a BA on a payments project",
            "BA in a product team",
            "Ward nurse, Baltimore, MD",
            "Baltimore MD 21201",
            "University of Maryland, Baltimore, MD",
            "Ana Ruiz, MD",
        ] {
            let found = names(text);
            assert!(
                !found.iter().any(|name| name.ends_with("degree")),
                "{text}: {found:?}"
            );
        }
        for (text, name) in [
            ("BS in Computer Science", "bachelor's degree"),
            ("BS Biology, 2014", "bachelor's degree"),
            ("BS in nursing", "bachelor's degree"),
            ("BA History, First Class, 2011", "bachelor's degree"),
            ("BA (Hons) Fine Art", "bachelor's degree"),
            ("2012 BA English", "bachelor's degree"),
            (
                "MS Computer Science, Ohio State University",
                "master's degree",
            ),
            ("MA History, University of Leeds", "master's degree"),
            ("B.A. 2011", "bachelor's degree"),
            ("M.D.", "medical degree"),
        ] {
            assert!(names(text).contains(&name), "{text}: {:?}", names(text));
        }
    }

    #[test]
    fn short_letters_with_many_meanings_are_doubtful() {
        for (text, name) in [
            ("Stage IV pressure ulcers", "intravenous"),
            ("AP Biology teacher", "accounts payable"),
            ("AR and AP", "accounts receivable"),
            ("Deployed to AWS ECS", "ECS card"),
            ("BA, University of Leeds", "bachelor's degree"),
            ("Ana Ruiz, MD", "medical degree"),
            ("lives in MA", "master's degree"),
        ] {
            let found = find(text);
            let term = found.iter().find(|term| term.name == name);
            assert!(term.is_some_and(|term| term.doubtful), "{text}: {found:?}");
        }
        assert!(names("Gave IV fluids").contains(&"intravenous"));
    }

    #[test]
    fn a_trade_or_a_role_is_no_certificate() {
        for (text, asked) in [
            ("HGV mechanic", "HGV licence"),
            ("LGV fitter", "HGV licence"),
            ("Class 1 listed buildings", "HGV Class 1"),
            ("Class 2 medical devices", "HGV Class 2"),
            ("Followed OSHA rules", "OSHA certification"),
            ("CSM for 40 accounts", "scrum certification"),
        ] {
            assert!(!shows(text, asked), "{text} does not show {asked}");
        }
        assert!(shows("Class 1 licence", "HGV licence"));
        assert!(shows("Certified Scrum Master", "scrum certification"));
    }

    #[test]
    fn a_season_and_a_verb_are_no_skills() {
        for text in [
            "Software Intern, Acme, Spring 2021",
            "Teaching assistant, Spring term",
            "- Polish glassware and cutlery",
        ] {
            assert_eq!(names(text), Vec::<&str>::new(), "{text}");
        }
        assert_eq!(names("Java, Spring, SQL"), ["Java", "Spring", "SQL"]);
        assert_eq!(names("Fluent in Polish"), ["Polish"]);
        assert_eq!(names("- Polish and German"), ["Polish", "German"]);
        for line in [
            "- Polish speaker",
            "Polish native",
            "Polish fluent",
            "Polish basic",
        ] {
            assert_eq!(names(line), ["Polish"], "{line}");
        }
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
        let mut seen: HashMap<String, (&str, &str)> = HashMap::new();
        for line in include_str!("terms.txt").lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (kind, forms) = line.split_once('|').unwrap();
            assert!(
                ["q", "s", "t", "l"].contains(&kind.trim_end_matches('~')),
                "{line}"
            );
            let name = forms.split(['|', ',']).next().unwrap();
            for form in forms.split('|') {
                let first = form.split(',').next().unwrap();
                for spelling in form.split(", ") {
                    assert_eq!(spelling.trim(), spelling, "{line}");
                    let words = tokens(spelling).len();
                    assert!(
                        (1..=crate::words::MAX_TERM_WORDS).contains(&words),
                        "{line}"
                    );
                    if let Some(other) = seen.insert(key(spelling), (name, first)) {
                        assert_eq!(other, (name, first), "{spelling} is listed twice");
                    }
                }
            }
        }
        assert!(TERMS.len() > 500);
    }

    #[test]
    fn a_tool_that_opens_a_line_is_the_tool() {
        for (text, tools) in [
            ("- Excel and Word", vec!["Excel", "Microsoft Word"]),
            ("Excel or similar", vec!["Excel"]),
            ("- React and other frameworks", vec!["React"]),
            ("Excel and powerpoint", vec!["Excel", "PowerPoint"]),
            (
                "- Excel Word PowerPoint",
                vec!["Excel", "Microsoft Word", "PowerPoint"],
            ),
            ("React Developer, Acme", vec!["React"]),
            ("- Excel skills", vec!["Excel"]),
            ("- Go the extra mile", vec![]),
            ("Go The Extra Mile", vec![]),
            ("- Go and meet customers", vec![]),
            ("Word of mouth brought us guests", vec![]),
            ("- Spring cleaning of 40 rooms", vec![]),
        ] {
            let found = names(text);
            assert_eq!(found, tools, "{text}");
        }
    }

    #[test]
    fn one_letter_is_a_language_only_where_it_can_be() {
        for text in [
            "grade C or above",
            "Maths, C or better",
            "GCSE Maths (C)",
            "GCSEs: English B, Maths C",
            "Maths C, English B",
            "Grades A to C",
            "A*-C",
            "grades B and C",
            "Class C",
            "Category: C",
            "Vitamin C",
            "Hepatitis B and C",
            "20 \u{b0}C",
            "at 180 C",
            "C/O 12 High Street",
            "C-suite",
            "C-level leaders",
            "Anna R. Lopez",
            "Anna R Lopez",
            "Mark R. Young",
            "R. Lopez",
            "Reference: R. Lopez",
            "J. R. Lopez",
            "C. R. Lopez",
            "Lopez, R., 2019",
            "Microsoft(R)",
            "the three C's",
        ] {
            let found = names(text);
            assert!(
                !found.contains(&"C") && !found.contains(&"R"),
                "{text}: {found:?}"
            );
        }
        for (text, language) in [
            ("C", "C"),
            ("- C and Rust", "C"),
            ("C, D and Rust", "C"),
            ("A C developer", "C"),
            ("Senior R Developer", "R"),
            ("Python R Java", "R"),
            ("Python, R. Fluent in German", "R"),
            ("Learned R. Then taught it", "R"),
            ("Statistics (R)", "R"),
            ("Statistics: R", "R"),
            ("Programming in C.", "C"),
            ("C-based firmware", "C"),
            ("C/C++", "C"),
            ("Python/R", "R"),
            ("Skills:\nGrade\nC", "C"),
            ("C 2019", "C"),
        ] {
            assert!(names(text).contains(&language), "{text}: {:?}", names(text));
        }
    }

    #[test]
    fn a_version_belongs_to_its_language() {
        for (text, language) in [
            ("C++17", "C++"),
            ("C++11/14", "C++"),
            ("C#10", "C#"),
            ("C# 12", "C#"),
            ("C\u{266f}", "C#"),
            ("C#.NET", "C#"),
            ("C#, Java", "C#"),
        ] {
            let found = names(text);
            assert!(
                found.contains(&language) && !found.contains(&"C"),
                "{text}: {found:?}"
            );
        }
    }

    #[test]
    fn a_term_repeated_without_end_is_found_quickly() {
        let start = std::time::Instant::now();
        for word in ["Python ", "C ", "R. ", "Excel and "] {
            assert!(find(&word.repeat(100_000)).len() <= 100_000);
        }
        // Comparing each with all others took minutes.
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
    }
}
