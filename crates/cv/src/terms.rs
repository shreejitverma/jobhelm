//! Skills, tools, and qualifications from many professions, under every common spelling.
//!
//! A general name and its narrower forms share a group, and only count in one direction: see
//! [`FoundTerm::shows`]. `terms.txt` says how the list is written.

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
    kind: TermKind,
    broad: bool,
    /// The exact characters needed, when capitals decide the meaning, as in `Go` or `IV`.
    exact: Option<&'static str>,
}

static TERMS: LazyLock<HashMap<String, Vec<Spelling>>> = LazyLock::new(|| {
    let mut terms: HashMap<String, Vec<Spelling>> = HashMap::new();
    for line in include_str!("terms.txt").lines() {
        let mut fields = line.split('|').map(str::trim);
        let mark = fields.next().unwrap_or_default();
        let broad = mark.ends_with('~');
        let kind = match mark.trim_end_matches('~') {
            "q" => TermKind::Qualification,
            "s" => TermKind::Skill,
            "t" => TermKind::Tool,
            _ => continue,
        };
        let mut name = None;
        for spellings in fields {
            let spellings: Vec<&'static str> = spellings.split(',').map(str::trim).collect();
            let form = spellings[0].trim_start_matches('=');
            let name = *name.get_or_insert(form);
            // A form alone matches in any case, unless an exact spelling of it is listed.
            let has_exact = spellings.iter().skip(1).any(|spelling| {
                spelling
                    .strip_prefix('=')
                    .is_some_and(|exact| key(exact) == key(form))
            });
            for (index, spelling) in spellings.iter().enumerate() {
                let exact = spelling.strip_prefix('=');
                if index == 0 && exact.is_none() && has_exact {
                    continue;
                }
                terms
                    .entry(key(spelling.trim_start_matches('=')))
                    .or_default()
                    .push(Spelling {
                        name,
                        form,
                        kind,
                        broad: broad && form == name,
                        exact,
                    });
            }
        }
    }
    terms
});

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
                    && (!EVERYDAY.contains(&exact)
                        || !starts_sentence(text, start, end) && !text[end..].starts_with('-'))
            });
            if fits {
                found.push(FoundTerm {
                    name: spelling.name,
                    form: spelling.form,
                    kind: spelling.kind,
                    broad: spelling.broad,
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
    let dotted =
        !exact.contains('.') || written.contains('.') || !exact.ends_with(char::is_uppercase);
    if !dotted {
        return false;
    }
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
            ("CSM", "PSM"),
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
        let mut seen: HashMap<String, (&str, &str)> = HashMap::new();
        for line in include_str!("terms.txt").lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (kind, forms) = line.split_once('|').unwrap();
            assert!(
                ["q", "s", "t"].contains(&kind.trim_end_matches('~')),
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
}
