//! Comparing a CV with a job text.

use super::checks::{self, JOB_TERMS_MISSING, JOB_TEXT_UNCLEAR};
use super::document::{Document, Section};
use super::posting::{Ask, asks, fields_of_study, sentences};
use super::posting_words::FIELDS;
use super::spelling::NAME_LINES;
use crate::model::{CvConfidence, CvImportance, CvJobMatch, CvKeyword};
use crate::terms::{self, FoundTerm, TermKind};
use crate::words::{excerpt, fold, key, phrases, tokens};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Below this share of the terms, in percent, a finding points to the lists. The usual share is
/// about a third, so most people should not see it.
const LOW_COVERAGE: u32 = 20;

/// Compares the two, and adds a finding when there is something to do.
pub(super) fn compare(document: &Document<'_>, job: &str) -> (CvJobMatch, Option<checks::Found>) {
    let wanted = asks(job);
    if wanted.is_empty() {
        let found = checks::Found::new(
            JOB_TEXT_UNCLEAR,
            "JobHelm could not pick out any skills or qualifications from the job text.",
            "Paste the full job description, including what the employer asks for, or compare the two yourself.",
        );
        return (
            CvJobMatch {
                advice: found.fix.clone(),
                ..CvJobMatch::default()
            },
            Some(found),
        );
    }
    let evidence = Evidence::new(document);
    let found: Vec<Found> = wanted.iter().map(|term| evidence.of(term)).collect();
    let chosen: BTreeSet<usize> = wanted
        .iter()
        .zip(&found)
        .filter(|(_, found)| matches!(found, Found::Clear(_)))
        .flat_map(|(term, _)| term.choices.iter().copied())
        .collect();

    let mut keywords: Vec<CvKeyword> = wanted
        .iter()
        .zip(&found)
        .map(|(term, found)| CvKeyword {
            term: term.term.clone(),
            importance: term.importance,
            confidence: match found {
                Found::Unclear(_) => CvConfidence::Possible,
                Found::Clear(_) | Found::Nothing => term.confidence,
            },
            in_cv: matches!(found, Found::Clear(_)),
            line: match found {
                Found::Clear(line) => Some(evidence.line(*line)),
                Found::Unclear(_) | Found::Nothing => None,
            },
            mentions: term.mentions,
            general: match found {
                Found::Unclear(said) => said.clone(),
                Found::Clear(_) | Found::Nothing => None,
            },
            alternatives: wanted
                .iter()
                .filter(|other| other.key != term.key && !other.choices.is_disjoint(&term.choices))
                .map(|other| other.term.clone())
                .collect(),
        })
        .zip(&wanted)
        .filter(|(keyword, term)| keyword.in_cv || term.alone || term.choices.is_disjoint(&chosen))
        .map(|(keyword, _)| keyword)
        .collect();
    keywords.sort_by_key(|keyword| {
        (
            keyword.confidence,
            std::cmp::Reverse(stress(keyword)),
            keyword.importance,
        )
    });
    summarise(keywords)
}

/// What a CV shows of a term.
enum Found {
    /// The line it is in.
    Clear(usize),
    /// It may be there: what the CV says instead, when that helps.
    Unclear(Option<String>),
    /// Nothing in the CV could be it.
    Nothing,
}

/// Words on the line of a qualification that someone does not have yet, or no longer.
const NOT_HELD: &[&str] = &[
    "anticipated",
    "candidate",
    "candidates",
    "expected",
    "expired",
    "lapsed",
    "not",
    "ongoing",
    "pending",
    "progress",
    "provisional",
    "pursuing",
    "student",
    "students",
    "studying",
    "towards",
    "trainee",
];

const DEGREES: &[&str] = &["bachelor's degree", "master's degree", "doctorate"];

const SCHOOLS: &[&str] = &[
    "academy",
    "college",
    "faculty",
    "institute",
    "polytechnic",
    "school",
    "university",
];

/// What a CV says, for asking whether it shows a term.
struct Evidence {
    text: String,
    /// Known terms, and the line of each that is there without a doubt.
    known: Vec<(FoundTerm, Option<usize>)>,
    /// Every phrase, with its first line.
    written: HashMap<String, usize>,
    /// Subjects of degrees with their line, and words that may be one.
    studied: HashMap<String, usize>,
    maybe_studied: HashSet<String>,
    /// The lines of each word, without its ending.
    lines_with: HashMap<String, Vec<usize>>,
    /// It names a degree, a licence, a certificate, or the standing in a profession.
    names_qualification: bool,
}

impl Evidence {
    fn new(document: &Document<'_>) -> Self {
        let cv = document.cv;
        let text = format!("{}\n{}", cv.text, cv.layout.header_footer);
        let breaks: Vec<usize> = text.match_indices('\n').map(|(at, _)| at).collect();
        let line_at = |at: usize| breaks.partition_point(|&end| end < at);
        let lines: Vec<&str> = text.split('\n').collect();
        // One line can hold thousands of terms, so each line is looked through once.
        let mut facts: Option<LineFacts> = None;
        let mut known: Vec<(FoundTerm, Option<usize>)> = Vec::new();
        for term in terms::find(&text) {
            let line = line_at(term.start);
            let start = line.checked_sub(1).map_or(0, |line| breaks[line] + 1);
            let here = match facts.take() {
                Some(here) if here.line == line => here,
                _ => LineFacts::new(document, line, lines[line]),
            };
            let is_clear = here.is_clear(&term, term.start - start);
            known.push((term, is_clear.then_some(line)));
            facts = Some(here);
        }
        let all_tokens = tokens(&text);
        let mut lines_with: HashMap<String, Vec<usize>> = HashMap::new();
        for token in &all_tokens {
            let lines = lines_with
                .entry(root(&fold(&text[token.start..token.end])))
                .or_default();
            let line = line_at(token.start);
            if lines.last() != Some(&line) {
                lines.push(line);
            }
        }
        let mut written = HashMap::new();
        phrases(&text, &all_tokens, |key, first, _| {
            let line = || line_at(all_tokens[first].start);
            written.entry(key.to_owned()).or_insert_with(line);
        });
        let names_qualification = words_of(&text)
            .any(|word| names_a_degree(word) || names_a_status(word))
            || known
                .iter()
                .any(|(term, _)| term.kind == TermKind::Qualification);
        let mut evidence = Self {
            known,
            written,
            studied: HashMap::new(),
            maybe_studied: HashSet::new(),
            lines_with,
            names_qualification,
            text,
        };
        let with_degree: HashSet<usize> = evidence
            .known
            .iter()
            .filter(|(term, _)| DEGREES.contains(&term.name))
            .filter_map(|(_, line)| *line)
            .collect();
        for (index, line) in document.lines.iter().enumerate() {
            let text = match line.text.split_once(':') {
                Some((_, rest)) if line.heading => rest,
                _ if line.heading => continue,
                _ => line.text,
            };
            let in_education = document.section_of(index) == Section::Education;
            evidence.read_subjects(index, text, with_degree.contains(&index), in_education);
        }
        evidence
    }

    /// Finds the subjects of degrees in a line. A school's name is no subject: "London School of
    /// Economics".
    fn read_subjects(&mut self, at: usize, line: &str, has_degree: bool, in_education: bool) {
        let words = |text: &str| -> Vec<String> {
            let tokens = tokens(text);
            tokens
                .iter()
                .map(|one| fold(&text[one.start..one.end]))
                .collect()
        };
        let names_degree = words(line).iter().any(|word| word == "degree");
        if in_education || names_degree {
            phrases(line, &tokens(line), |key, _, _| {
                self.maybe_studied.insert(subject(key));
            });
        }
        if !has_degree && !names_degree {
            return;
        }
        let parts: Vec<&str> = line
            .split(", ")
            .filter(|part| {
                !words(part)
                    .iter()
                    .any(|word| SCHOOLS.contains(&word.as_str()))
            })
            .collect();
        let line = parts.join(", ");
        for sentence in sentences(&line) {
            let tokens = tokens(&sentence);
            self.studied.extend(
                fields_of_study(&sentence, &tokens)
                    .into_iter()
                    .map(|(start, end)| (subject(&key(&sentence[start..end])), at)),
            );
            // "Biology degree"
            let word = |at: usize| fold(&sentence[tokens[at].start..tokens[at].end]);
            if let Some(degree) = (0..tokens.len()).find(|&at| word(at) == "degree") {
                let before = (degree.saturating_sub(3)..degree)
                    .map(|first| &sentence[tokens[first].start..tokens[degree - 1].end])
                    .find(|phrase| FIELDS.contains(&fold(phrase).as_str()));
                self.studied
                    .extend(before.map(|phrase| (subject(&key(phrase)), at)));
            }
        }
    }

    fn of(&self, asked: &Ask) -> Found {
        if asked.is_field {
            let field = subject(&asked.key);
            return if let Some(line) = self.studied.get(&field) {
                Found::Clear(*line)
            } else if self.names_qualification
                || self.maybe_studied.contains(&field)
                || self.written.contains_key(&asked.key)
            {
                Found::Unclear(None)
            } else {
                Found::Nothing
            };
        }
        let Some(term) = &asked.known else {
            // "Act as key worker" is not ACT.
            let is_short =
                asked.term.chars().count() > 1 && !asked.term.contains(char::is_lowercase);
            let Some(line) = self.written.get(&asked.key) else {
                return Found::Nothing;
            };
            return if is_short && !words_of(&self.text).any(|word| word == asked.term) {
                Found::Unclear(None)
            } else {
                Found::Clear(*line)
            };
        };
        let said = |found: &FoundTerm| {
            let words: Vec<&str> = self.text[found.start..found.end]
                .split_whitespace()
                .collect();
            words.join(" ")
        };
        let shows = |found: &FoundTerm| {
            // "Full UK driving licence" says all of "full driving licence".
            let words = |text: &str| -> HashSet<String> {
                tokens(text).into_iter().map(|token| token.stem).collect()
            };
            found.shows(term)
                || found.name == term.name && words(term.form).is_subset(&words(&said(found)))
        };
        let mut proof = self.known.iter().filter(|(found, _)| shows(found));
        if let Some(line) = proof.find_map(|(_, line)| *line) {
            return Found::Clear(line);
        }
        // Another form of the same thing can be all that the person wrote about it.
        let related = self
            .known
            .iter()
            .filter(|(found, _)| found.name == term.name);
        if let Some(said) = related.map(|(found, _)| said(found)).next() {
            let is_same = said.eq_ignore_ascii_case(&asked.term);
            return Found::Unclear((!is_same).then_some(said));
        }
        if self.may_say(term) {
            Found::Unclear(None)
        } else {
            Found::Nothing
        }
    }

    /// A line of the CV, as far as a person needs it to find the place.
    fn line(&self, line: usize) -> String {
        let text = self.text.split('\n').nth(line).unwrap_or_default();
        excerpt(text.trim_start_matches([' ', '-', '\u{2022}']), 90)
    }

    /// True when the CV has words that could be a term, in any form or capitals. Nobody is told
    /// that something is missing when they may have written it in their own way.
    fn may_say(&self, term: &FoundTerm) -> bool {
        let spellings = terms::spellings(term.name);
        if term.kind == TermKind::Qualification && self.names_qualification {
            return true;
        }
        let is_part = |word: &str| {
            let word = root(&fold(word));
            // "MySQL" for SQL.
            term.kind == TermKind::Tool
                && word.chars().count() >= 3
                && self.lines_with.keys().any(|other| other.ends_with(&word))
        };
        let is_related = PRODUCTS.iter().any(|(category, products)| {
            let has = |name: &str| self.known.iter().any(|(found, _)| found.name == name);
            *category == term.name && products.iter().any(|product| has(product))
                || products.contains(&term.name) && has(category)
        });
        is_related
            || is_part(term.form)
            || spellings.iter().any(|(form, spelling)| {
                let initials: String = words_of(spelling)
                    .filter_map(|word| word.chars().next())
                    .collect();
                self.written.contains_key(&key(spelling))
                    // "CSM" for Certified Scrum Master.
                    || initials.chars().count() >= 3 && self.written.contains_key(&key(&initials))
                    || (*form == term.form || term.form == term.name)
                        && self.has_line_with(spelling)
            })
    }

    /// True when one line has the words that matter in a phrase, whatever their endings and order.
    fn has_line_with(&self, phrase: &str) -> bool {
        let mut lines: Vec<&Vec<usize>> = Vec::new();
        for token in tokens(phrase) {
            let word = fold(&phrase[token.start..token.end]);
            if !GENERAL.contains(&word.as_str()) {
                let Some(with) = self.lines_with.get(&root(&word)) else {
                    return false;
                };
                lines.push(with);
            }
        }
        let Some(fewest) = lines.iter().min_by_key(|with| with.len()) else {
            return false;
        };
        let mut candidates = fewest.iter();
        candidates.any(|line| lines.iter().all(|with| with.binary_search(line).is_ok()))
    }
}

/// Kinds of tools, and products of each kind. Someone who names one may well know the other.
const PRODUCTS: &[(&str, &[&str])] = &[
    (
        "Microsoft Office",
        &["Excel", "Microsoft Word", "PowerPoint", "Outlook"],
    ),
    (
        "spreadsheets",
        &["Excel", "Microsoft Office", "Google Workspace"],
    ),
    (
        "Adobe Creative Suite",
        &["Photoshop", "Illustrator", "InDesign"],
    ),
    ("CRM", &["Salesforce", "HubSpot"]),
    ("ERP", &["SAP", "NetSuite"]),
    ("ERP system", &["SAP", "NetSuite"]),
    ("CAD", &["AutoCAD", "SolidWorks"]),
    ("electronic patient records", &["Epic", "Cerner"]),
];
/// Words of a term that say little about what it is.
const GENERAL: &[&str] = &[
    "a",
    "and",
    "card",
    "certificate",
    "certification",
    "certified",
    "degree",
    "for",
    "in",
    "licence",
    "license",
    "licensed",
    "of",
    "on",
    "or",
    "qualified",
    "registered",
    "registration",
    "skill",
    "skills",
    "the",
    "to",
];

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '.' | '\'' | '\u{2019}'))
        .filter(|word| !word.is_empty())
}

/// True for a word about studying, or the letters of a degree.
fn names_a_degree(word: &str) -> bool {
    const WORDS: &[&str] = &[
        "bachelor",
        "bachelors",
        "college",
        "degree",
        "degrees",
        "diploma",
        "doctor",
        "doctoral",
        "doctorate",
        "graduate",
        "graduated",
        "honors",
        "honours",
        "hons",
        "master",
        "masters",
        "polytechnic",
        "postgraduate",
        "undergraduate",
        "university",
        "bba",
        "bcom",
        "bds",
        "beng",
        "bfa",
        "bsc",
        "bsn",
        "btech",
        "dphil",
        "llb",
        "llm",
        "mba",
        "mbbs",
        "mbchb",
        "meng",
        "mfa",
        "mphil",
        "msc",
        "msci",
        "msn",
        "mtech",
        "pgce",
        "phd",
    ];
    /// Words or names in small letters.
    const CAPITALS: &[&str] = &[
        "aa", "as", "ba", "be", "bed", "bs", "do", "edd", "jd", "ma", "md", "me", "med", "mph",
        "ms", "msw",
    ];
    let plain: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
    let folded = fold(&plain);
    let capitals = || plain.chars().filter(|c| c.is_uppercase()).count() >= 2;
    WORDS.contains(&folded.as_str()) || CAPITALS.contains(&folded.as_str()) && capitals()
}

/// True for a word about a licence, a certificate, or the standing in a profession.
fn names_a_status(word: &str) -> bool {
    const WORDS: &[&str] = &[
        "accredited",
        "apprentice",
        "apprenticeship",
        "attorney",
        "barrister",
        "certificate",
        "certificates",
        "certification",
        "certified",
        "chartered",
        "lawyer",
        "licence",
        "licences",
        "license",
        "licensed",
        "licenses",
        "licensure",
        "qualification",
        "qualifications",
        "qualified",
        "registered",
        "registration",
        "solicitor",
    ];
    WORDS.contains(&fold(word).as_str())
}

/// A word without the ending that changes with its use: "planned" and "planning" are "plan", and a
/// trade and its skill, such as "carpenter" and "carpentry", are one.
fn root(word: &str) -> String {
    let long = |rest: &&str| rest.chars().count() >= 3;
    let mut rest = word;
    if let Some(skill) = rest.strip_suffix("ysis") {
        rest = skill;
    } else if !rest.ends_with("ss") {
        rest = rest.strip_suffix('s').filter(long).unwrap_or(rest);
    }
    for endings in [&["ing", "ed", "ment", "ry"][..], &["er", "e"], &["yst"]] {
        rest = endings
            .iter()
            .find_map(|ending| rest.strip_suffix(ending).filter(long))
            .unwrap_or(rest);
    }
    let mut letters: Vec<char> = rest.chars().collect();
    if letters.len() > 3 && letters[letters.len() - 1] == letters[letters.len() - 2] {
        letters.pop();
    }
    letters.into_iter().collect()
}

/// One key for the names of one subject.
fn subject(key: &str) -> String {
    let key = if matches!(key, "math" | "maths") {
        "mathematics"
    } else {
        key
    };
    crate::words::key(key)
}

/// What a line of the CV, or of its header and footer, says about the terms in it.
struct LineFacts {
    line: usize,
    /// `None` in a header or footer.
    section: Option<Section>,
    /// It is short, and can be all name.
    is_name: bool,
    /// Parts that can be a name: "Ruby Patel | Leeds".
    names: Vec<(usize, usize)>,
    /// It says that a qualification is not held yet, or no longer.
    is_open: bool,
    /// Where its languages are spoken, and not a kitchen or a school.
    spoken: Vec<(usize, usize)>,
}

impl LineFacts {
    fn new<'a>(document: &Document<'_>, line: usize, text: &'a str) -> Self {
        let section = (line < document.lines.len()).then(|| document.section_of(line));
        let words = |text: &'a str| {
            text.split(|c: char| !c.is_alphanumeric())
                .filter(|word| !word.is_empty())
        };
        let is_name = |text: &'a str| {
            words(text).take(5).count() <= 4
                && words(text).all(|word| word.starts_with(char::is_uppercase))
        };
        let at_top = match section {
            None => true,
            Some(section) => {
                section == Section::Top && line < NAME_LINES && document.lines.len() > 1
            }
        };
        // "Dawn" on one line, and "French" on the next.
        let is_second = line == 1
            && section.is_some()
            && document.lines[0].text.split_whitespace().nth(1).is_none();
        let mut names = Vec::new();
        if at_top {
            let mut start = 0;
            for part in text.split(['|', ',', '\t', '\u{2022}', '\u{b7}']) {
                if words(part).nth(1).is_some() && is_name(part) {
                    names.push((start, start + part.len()));
                }
                start += part.len();
                start += text[start..].chars().next().map_or(0, char::len_utf8);
            }
        }
        Self {
            line,
            section,
            is_name: at_top && (section.is_none() || line == 0 || is_second) && is_name(text),
            names,
            is_open: words(text).any(|word| NOT_HELD.contains(&fold(word).as_str())),
            spoken: spoken(text, at_top),
        }
    }

    /// True when a term that starts at `at` is surely meant.
    fn is_clear(&self, term: &FoundTerm, at: usize) -> bool {
        // A name at the top can hold any word: "Ruby Patel".
        let is_in = |parts: &[(usize, usize)]| {
            let part = parts.partition_point(|(start, _)| *start <= at);
            part.checked_sub(1).is_some_and(|part| at < parts[part].1)
        };
        if self.is_name || is_in(&self.names) && term.kind != TermKind::Qualification {
            return false;
        }
        if term.is_language {
            return match self.section {
                None => false,
                Some(Section::Languages) => true,
                Some(_) => is_in(&self.spoken),
            };
        }
        // "Reported to senior leadership"
        let is_only_a_word = term.broad && self.section != Some(Section::Skills);
        let is_not_held = term.kind == TermKind::Qualification && self.is_open;
        !term.doubtful && !is_only_a_word && !is_not_held
    }
}

/// The parts of a line in which languages are spoken: next to a word such as "fluent", or all of
/// it when it is a list of languages and nothing else, which at the top can be a name.
fn spoken(text: &str, at_top: bool) -> Vec<(usize, usize)> {
    const SPOKEN: &[&str] = &[
        "bilingual",
        "conversational",
        "fluent",
        "fluently",
        "speak",
        "speaker",
        "speaks",
        "spoken",
    ];
    /// These are written next to a kitchen or a school too.
    const LEVELS: &[&str] = &[
        "a1",
        "a2",
        "advanced",
        "and",
        "b1",
        "b2",
        "basic",
        "beginner",
        "c1",
        "c2",
        "in",
        "intermediate",
        "language",
        "languages",
        "level",
        "mother",
        "native",
        "professional",
        "proficiency",
        "proficient",
        "tongue",
        "working",
        "written",
    ];
    let mut parts: Vec<(usize, usize)> = Vec::new();
    // The part that is open: where it starts and ends, and whether it says that it is spoken.
    let mut open: Option<(usize, usize, bool)> = None;
    let mut is_list = true;
    let mut start = 0;
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let at = start;
        start += word.len();
        start += text[start..].chars().next().map_or(0, char::len_utf8);
        if word.is_empty() {
            continue;
        }
        let folded = fold(word);
        // "Fluent Arabic-speaking patients" are not the person.
        if matches!(folded.as_str(), "speaking" | "interpreter" | "interpreters") {
            open = None;
        }
        let says_so = SPOKEN.contains(&folded.as_str());
        if says_so || LEVELS.contains(&folded.as_str()) || terms::names_a_language(word) {
            let (from, _, before) = open.unwrap_or((at, at, false));
            open = Some((from, at + word.len(), before || says_so));
        } else {
            is_list = false;
            parts.extend(
                open.take()
                    .filter(|part| part.2)
                    .map(|part| (part.0, part.1)),
            );
        }
    }
    parts.extend(open.filter(|part| part.2).map(|part| (part.0, part.1)));
    if is_list && !at_top {
        vec![(0, text.len())]
    } else {
        parts
    }
}

/// The share of clear terms the CV has, and what to do about the rest.
fn summarise(keywords: Vec<CvKeyword>) -> (CvJobMatch, Option<checks::Found>) {
    // Only what is clear counts, so that a wrong guess never makes a CV look worse.
    let clear = || {
        keywords
            .iter()
            .filter(|keyword| keyword.confidence == CvConfidence::Clear)
    };
    let missing: Vec<&str> = clear()
        .filter(|keyword| !keyword.in_cv)
        .map(|keyword| keyword.term.as_str())
        .collect();
    let all = clear().count();
    let shown = all - missing.len();
    let coverage = (shown * 100)
        .checked_div(all)
        .and_then(|share| u32::try_from(share).ok());
    let words = if all == 1 { "word" } else { "words" };
    let mut advice = match coverage {
        None => "JobHelm is not sure what this job text asks for, so it does not compare the two. Read the text yourself for what matters most.".to_owned(),
        Some(_) => format!(
            "JobHelm found {shown} of the {all} {words} it is sure about in your CV. A third to a half is common, and in one large sample a higher share did not bring more interviews. {}",
            if missing.is_empty() {
                "Check that each one is easy to see."
            } else {
                "The ones it did not find start with what the job stresses most. If one does not apply to you, leave it out."
            }
        ),
    };
    let unsure = keywords
        .iter()
        .any(|keyword| keyword.confidence == CvConfidence::Possible && !keyword.in_cv);
    if unsure {
        advice.push_str(" JobHelm is less sure about the possible ones, and they are not in that count. Check whether your CV already says them in other words, and skip any that do not sound like part of the job.");
    }
    let found = (coverage.is_some_and(|share| share < LOW_COVERAGE) && !missing.is_empty()).then(|| {
        let list = missing.iter().take(5).copied().collect::<Vec<_>>().join(", ");
        checks::Found::new(
            JOB_TERMS_MISSING,
            format!("The job text stresses some words that JobHelm did not find in your CV. First among them: {list}."),
            "If one applies to you, use the job's word, and say where you used it. Never add something you do not have. Nobody needs all of it: a third to a half is common.",
        )
    });
    (
        CvJobMatch {
            keywords,
            coverage,
            advice,
        },
        found,
    )
}

/// How much the job text stresses a term: where it is asked for, and how often.
fn stress(keyword: &CvKeyword) -> u32 {
    let asked = match keyword.importance {
        CvImportance::Required => 4,
        CvImportance::Mentioned => 2,
        CvImportance::Preferred => 1,
    };
    asked + keyword.mentions.saturating_sub(1).min(4)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::from_text;
    use crate::model::CvText;

    fn compare(cv: &CvText, job: &str) -> (CvJobMatch, Option<checks::Found>) {
        super::compare(&Document::new(cv, 2026), job)
    }

    fn lists(cv: &str, job: &str) -> (Vec<String>, Vec<String>) {
        let (comparison, _) = compare(&from_text(cv).unwrap(), job);
        let terms = |in_cv: bool| {
            comparison
                .keywords
                .iter()
                .filter(|keyword| keyword.in_cv == in_cv)
                .map(|keyword| keyword.term.clone())
                .collect()
        };
        (terms(true), terms(false))
    }

    #[test]
    fn a_field_of_study_needs_a_degree_or_the_education_section() {
        let asks = |field: &str| format!("Requirements\n- Bachelor's degree in {field}\n");
        let has = |cv: &str, field: &str| {
            let (matched, _) = lists(cv, &asks(field));
            matched.iter().any(|term| term.eq_ignore_ascii_case(field))
        };
        for (cv, field) in [
            (
                "Ana Ruiz\n\nEducation\nLeeds High School, 2010",
                "Education",
            ),
            ("Ana Ruiz\n\nWork History\nCook, Acme", "History"),
            (
                "Ana Ruiz\n\nSkills\nStrong communication skills",
                "Communication",
            ),
            (
                "Ana Ruiz\n\nExperience\nMarketing assistant, film studio",
                "Marketing",
            ),
            (
                "Ana Ruiz\n\nEducation\nGCSEs in English and Maths",
                "English",
            ),
        ] {
            assert!(!has(cv, field), "{field}: {cv}");
        }
        for (cv, field) in [
            ("Ana Ruiz\nB.A. in Education, 2010", "Education"),
            (
                "Ana Ruiz\n\nEducation\nBSc Maths, University of Leeds, 2010",
                "Mathematics",
            ),
            ("Ana Ruiz\n\nEducation: BSc English, 2010", "English"),
            ("Ana Ruiz\nI have a biology degree.", "Biology"),
        ] {
            assert!(has(cv, field), "{field}: {cv}");
        }
        // A heading is no answer to a choice either.
        let (matched, missing) = lists(
            "Ana Ruiz\n\nEducation\nLeeds High School, 2010",
            "Requirements\n- Degree in education, psychology or sociology\n",
        );
        assert_eq!(matched, Vec::<String>::new());
        assert_eq!(missing, ["psychology", "sociology", "education"]);
    }

    /// What the CV may have is asked about, and never called missing or there.
    #[test]
    #[expect(clippy::too_many_lines, reason = "one table")]
    fn what_is_not_clear_is_possible() {
        let confidence = |cv: &str, job: &str| {
            let cv = format!("Ana Ruiz\n\n{cv}");
            let job = format!("Requirements\n- {job}\n");
            let (comparison, _) = compare(&from_text(&cv).unwrap(), &job);
            let keyword = &comparison.keywords[0];
            match (keyword.in_cv, keyword.confidence) {
                (true, _) => "has",
                (false, CvConfidence::Possible) => "possible",
                (false, CvConfidence::Clear) => "missing",
            }
        };
        let mut wrong = Vec::new();
        for (cv, job, want) in [
            (
                "Education\nBA Drama, University of Kent, 2012",
                "Bachelor's degree",
                "possible",
            ),
            (
                "Education\nBS Kinesiology, Ohio State University, 2014",
                "Bachelor's degree",
                "possible",
            ),
            (
                "Education\nUniversity of Leeds, BA, 2012",
                "Bachelor's degree",
                "possible",
            ),
            ("Education\nB.A. Drama, 2012", "Bachelor's degree", "has"),
            ("Education\nDegree: BA", "Bachelor's degree", "possible"),
            (
                "Education\nMS Computer Science, Ohio State University",
                "Master's degree",
                "possible",
            ),
            (
                "Education\nMA History, University of Leeds",
                "Master's degree",
                "possible",
            ),
            (
                "Education\nBoston University, Boston, MA",
                "Master's degree",
                "possible",
            ),
            (
                "Experience\nContract BA in Payments",
                "Bachelor's degree",
                "possible",
            ),
            (
                "Experience\nBA in London, Acme Bank",
                "Bachelor's degree",
                "possible",
            ),
            (
                "Experience\nFitted alarms to BS 5839",
                "Bachelor's degree",
                "possible",
            ),
            ("Experience\nMD in Acme Foods", "Medical degree", "possible"),
            (
                "Experience\nMD from 2015 to 2019",
                "Medical degree",
                "possible",
            ),
            (
                "Experience\nLittle Rock, AR 72201",
                "Accounts receivable",
                "possible",
            ),
            (
                "Experience\nTreated stage IV pressure ulcers",
                "Intravenous therapy",
                "possible",
            ),
            (
                "Experience\nAP Biology teacher",
                "Accounts payable",
                "possible",
            ),
            ("Experience\nDeployed to AWS ECS", "ECS card", "possible"),
            ("Skills\nPolish native", "Polish", "has"),
            (
                "Experience\nWaiter, Casa Spanish Kitchen",
                "Spanish",
                "possible",
            ),
            ("Experience\nWaiter, fluent in Spanish", "Spanish", "has"),
            (
                "Skills\nFull UK driving licence",
                "Full driving licence",
                "has",
            ),
            ("Skills\nHGV Class 2", "HGV Class 1", "possible"),
            ("Skills\nCNC milling", "CNC machining", "has"),
            ("Skills\nSix Sigma Green Belt", "Lean Six Sigma", "possible"),
            (
                "Skills\nPRINCE2 Practitioner",
                "PRINCE2 Foundation",
                "possible",
            ),
            ("Education\nBSc Maths", "Degree in mathematics", "has"),
            (
                "Education\nBSc Mathematics, London School of Economics",
                "Degree in economics",
                "possible",
            ),
            (
                "Education\nBA History, Manchester Business School",
                "Degree in business",
                "possible",
            ),
            (
                "Education\nGCSEs\n- Mathematics (7)",
                "Degree in mathematics",
                "possible",
            ),
            (
                "Education\nTreasurer of the marketing society",
                "Degree in marketing",
                "possible",
            ),
            (
                "Experience\nMarketing Graduate Scheme, Acme",
                "Degree in marketing",
                "possible",
            ),
        ] {
            let got = confidence(cv, job);
            if got != want {
                wrong.push(format!("{cv:?}: {job}: want {want}, got {got}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        for (name, tool) in [
            ("Tom Jenkins", "Jenkins"),
            ("Ruby Patel", "Ruby"),
            ("Maya Lopez", "Maya"),
            ("Cassandra Jones", "Cassandra"),
        ] {
            let (matched, _) = lists(
                &format!("{name}\n\nExperience\nCook"),
                &format!("Requirements\n- {tool}\n"),
            );
            assert_eq!(matched, Vec::<String>::new(), "{name}");
        }
    }

    /// Whoever has it in other words is asked, and only someone with nothing like it is told
    /// that it is missing.
    #[test]
    #[expect(clippy::too_many_lines, reason = "one table")]
    fn what_may_be_held_in_other_words_is_never_missing() {
        let answer = |cv: &str, job: &str, asked: &str| {
            let cv = from_text(&format!("Ana Ruiz\n\n{cv}")).unwrap();
            let (comparison, _) = compare(&cv, &format!("Requirements\n- {job}\n"));
            let mut keywords = comparison.keywords.iter();
            let keyword = keywords.find(|one| one.term.eq_ignore_ascii_case(asked));
            keyword.map_or("not asked", |keyword| {
                match (keyword.in_cv, keyword.confidence) {
                    (true, _) => "has",
                    (false, CvConfidence::Possible) => "possible",
                    (false, CvConfidence::Clear) => "missing",
                }
            })
        };
        let mut wrong = Vec::new();
        let mut check = |cv: &str, job: &str, asked: &str, want: &str| {
            let got = answer(cv, job, asked);
            if got != want {
                wrong.push(format!("{cv:?}: {job}: {asked}: want {want}, got {got}"));
            }
        };
        for (job, cvs) in [
            (
                "Master's degree",
                &[
                    "Masters in Physics",
                    "LLM, University of Leeds",
                    "MSci",
                    "Master in Finance",
                    "M.Tech",
                ][..],
            ),
            (
                "Bachelor's degree",
                &[
                    "B.Tech",
                    "BFA",
                    "B.E.",
                    "History degree",
                    "Degree in History",
                    "PhD Physics",
                    "BSC (HONS) ADULT NURSING",
                    "Bsc Nursing",
                ],
            ),
            ("Medical degree", &["MBBS"]),
            ("Law degree", &["JD, Harvard Law School", "LLB Law"]),
            ("Qualified solicitor", &["Solicitor"]),
            ("RN license", &["Registered Nurse"]),
            ("Licensed attorney", &["Attorney"]),
            ("HGV Class 1", &["Class 1 HGV driver"]),
            ("Certified Scrum Master", &["CSM"]),
            ("SQL", &["MySQL and PostgreSQL", "python, sql"]),
            ("Excel", &["Microsoft Office", "word, excel and outlook"]),
            ("Spanish", &["Worked in spanish kitchens"]),
            ("Patient care", &["Cared for 12 patients"]),
            (
                "Project management",
                &["Project Manager, Acme", "Managed projects worth 2m"],
            ),
            ("Software engineering", &["Software Engineer, Acme"]),
            ("Software development", &["Software Developer, Acme"]),
            ("Data analysis", &["Data Analyst, Acme"]),
            ("Carpentry", &["Carpenter, Acme"]),
            ("Microsoft Office", &["Excel, PowerPoint"]),
            (
                "Spreadsheets",
                &["Skills\nExcel", "Skills\nMicrosoft Office"],
            ),
            ("Adobe Creative Suite", &["Photoshop"]),
            ("Photoshop", &["Adobe Creative Suite"]),
            ("CRM", &["Salesforce"]),
            ("Salesforce", &["CRM"]),
            ("ERP", &["SAP"]),
            ("CAD", &["SolidWorks"]),
            ("Electronic patient records", &["Skills\nEpic"]),
            ("Full UK driving licence", &["HGV Class 1, CPC"]),
            ("Driver's license", &["Class A CDL"]),
            ("Bachelor's degree", &["PGCE"]),
            ("Lesson planning", &["Planned lessons"]),
        ] {
            for cv in cvs {
                check(cv, job, job, "possible");
            }
            check("Cook at a small cafe", job, job, "missing");
        }
        let engineering = "Degree in Electrical, Mechanical, or Computer Engineering";
        for (cv, job, asked, want) in [
            ("fluent in spanish", "Spanish", "Spanish", "possible"),
            ("SPANISH (NATIVE)", "Spanish", "Spanish", "possible"),
            ("BSN, 2015", "Degree in nursing", "nursing", "possible"),
            ("LLB, 2015", "Degree in law", "law", "possible"),
            (
                "BS Electrical Engineering",
                engineering,
                "Mechanical",
                "possible",
            ),
            (
                "BS Electrical Engineering",
                engineering,
                "Computer Engineering",
                "possible",
            ),
            (
                "Excellent communication skills",
                "Bachelor's degree and excellent communication skills",
                "communication",
                "not asked",
            ),
            (
                "Cook",
                "Bachelor's degree, strong communication skills",
                "communication",
                "not asked",
            ),
            (
                "Cook",
                "Degree in biology and history",
                "history",
                "missing",
            ),
        ] {
            check(cv, job, asked, want);
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// The CV has the words, and says something else with them.
    #[test]
    #[expect(clippy::too_many_lines, reason = "one table")]
    fn words_about_something_else_are_no_evidence() {
        let degree = |field: &str| format!("Degree in {field}");
        for (cv, job, want) in [
            (
                "Ana Ruiz\n\nDegree-educated marketing professional",
                degree("marketing"),
                false,
            ),
            (
                "Ana Ruiz\n\nDegree-qualified engineer working in finance",
                degree("finance"),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\nBSc (Hons) Biology, 2012",
                degree("biology"),
                true,
            ),
            (
                "Ana Ruiz\n\nEducation\nBSc First Class Honours in Biology",
                degree("biology"),
                true,
            ),
            (
                "Ana Ruiz\n\nEducation\nDegree in applied biology",
                degree("biology"),
                true,
            ),
            (
                "Ana Ruiz\n\nExperience\nTaught conversational English to Japanese adults",
                "Japanese".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nGuest speaker at the German Chamber of Commerce",
                "German".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nWaiter, fluent in French and German",
                "German".into(),
                true,
            ),
            (
                "Ana Ruiz\n\nExperience\nAcme Corp, Boston, MA - Marketing Manager",
                "Master's degree".into(),
                false,
            ),
            (
                "Ana Ruiz | Boston, MA | Marketing Manager\n\nExperience\nCook",
                "Master's degree".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nHSBC, BA, Finance Transformation",
                "Bachelor's degree".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\nBS EN ISO 9606-1 coded welder",
                "Bachelor's degree".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\nMS PowerPoint and Outlook, Leeds City College",
                "Master's degree".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nServed Spanish-speaking customers",
                "Spanish".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nBooked interpreters for Arabic-speaking patients",
                "Arabic".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nLed a fluent Spanish-speaking team",
                "Spanish".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nAct as key worker for 12 families",
                "Experience with ACT".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nUsed ACT with 12 families",
                "Experience with ACT".into(),
                true,
            ),
            (
                "Ana Ruiz\n\nExperience\nLed 360-degree marketing campaigns",
                "Degree in marketing".into(),
                false,
            ),
            (
                "Ana Ruiz, BSc, Marketing Manager\n\nExperience\nCook",
                "Degree in marketing".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nSkills\nProvisional driving licence",
                "Driving licence".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\nACCA (in progress)",
                "ACCA".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nReported weekly to senior leadership",
                "Leadership skills".into(),
                false,
            ),
            ("Dawn\nFrench\n\nExperience\nCook", "French".into(), false),
            ("Tom\nJenkins\n\nExperience\nCook", "Jenkins".into(), false),
            (
                "Ana Ruiz\n\nEducation\nMBA, 2015",
                "Master's degree".into(),
                true,
            ),
            (
                "Ana Ruiz\n\nEducation\nMaster of Arts in History",
                "Master's degree".into(),
                true,
            ),
            (
                "Ana Ruiz\n\nEducation\nPhD candidate in Physics",
                "PhD".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\nCFA Level II candidate",
                "CFA".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\nBSc Nursing, anticipated May 2027",
                "Bachelor's degree".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nExperience\nSupervised 2 PhD students",
                "PhD".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\nACCA, results pending",
                "ACCA".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\n- MS PowerPoint, 2015",
                "Master's degree".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\n- MS Project, 2015",
                "Master's degree".into(),
                false,
            ),
            (
                "Ana Ruiz\n\nEducation\nMS Kinesiology, Ohio State University",
                "Master's degree".into(),
                false,
            ),
            (
                "Curriculum Vitae\nTom Jenkins\n\nExperience\nCook",
                "Jenkins".into(),
                false,
            ),
            (
                "Ana Ruiz\nPython\n\nExperience\nCook",
                "Python".into(),
                true,
            ),
        ] {
            let (comparison, _) =
                compare(&from_text(cv).unwrap(), &format!("Requirements\n- {job}\n"));
            let in_cv = comparison.keywords.first().map(|keyword| keyword.in_cv);
            assert_eq!(in_cv, Some(want), "{cv}: {job}");
        }
    }

    #[test]
    fn each_word_is_shown_with_the_line_it_was_found_in() {
        let cv = "Ana Ruiz\n\nExperience\nCook, Acme\n- Kept stock in Excel\n\nEducation\nBSc Biology, Leeds";
        let job = "Requirements\n- Excel\n- Degree in biology\n- Kafka\n";
        let (comparison, _) = compare(&from_text(cv).unwrap(), job);
        let line = |term: &str| {
            let mut keywords = comparison.keywords.iter();
            keywords.find(|one| one.term == term).unwrap().line.clone()
        };
        assert_eq!(line("Excel").as_deref(), Some("Kept stock in Excel"));
        assert_eq!(line("biology").as_deref(), Some("BSc Biology, Leeds"));
        assert_eq!(line("Kafka"), None);
    }

    /// Someone who has one qualification may have written another in their own way.
    #[test]
    fn a_qualification_is_not_missing_from_a_cv_with_another() {
        for (cv, job) in [
            (
                "PGCE Secondary Mathematics, University of Leeds\nQualified Teacher Status",
                "Recognised teaching qualification",
            ),
            (
                "Licensed attorney, State Bar of California",
                "Admitted to the bar",
            ),
            (
                "Apprentice electrician, 2008 - 2012",
                "Completed apprenticeship",
            ),
            ("Registered nurse", "Security clearance"),
            ("First aid certificate", "Early years qualification"),
        ] {
            let of = |cv: &str| {
                let cv = from_text(&format!("Ana Ruiz\n\n{cv}")).unwrap();
                let (comparison, _) = compare(&cv, &format!("Requirements\n- {job}\n"));
                let keyword = &comparison.keywords[0];
                (keyword.in_cv, keyword.confidence)
            };
            assert_eq!(of(cv), (false, CvConfidence::Possible), "{cv}: {job}");
            assert_eq!(
                of("Cook at a small cafe"),
                (false, CvConfidence::Clear),
                "{job}"
            );
        }
    }

    #[test]
    fn the_total_is_only_of_what_is_sure() {
        let job = "Requirements\n- Excel\n- Salesforce\n- Spanish\n";
        let (comparison, _) = compare(&from_text("Excel. Used CRM.").unwrap(), job);
        let advice = &comparison.advice;
        assert!(
            advice.contains("JobHelm found 1 of the 2 words it is sure about"),
            "{advice}"
        );
        assert!(
            advice.contains("whether your CV already says them"),
            "{advice}"
        );
    }

    /// Contact details are often in a Word header.
    #[test]
    fn a_header_proves_no_more_than_the_page() {
        for (header, job, want) in [
            (
                "Jane Doe | Boston, MA | 617-555-0136",
                "Master's degree",
                false,
            ),
            ("Baltimore, MD", "Medical degree", false),
            ("Tom Jenkins", "Jenkins", false),
            (
                "Tom Jenkins | 0113 496 0000 | Leeds | Page 1",
                "Jenkins",
                false,
            ),
            ("French Street 5, Leeds LS1 4AP", "French", false),
            ("Jane Doe, registered nurse", "Registered nurse", true),
        ] {
            let mut cv = from_text("Experience\nCook, Acme").unwrap();
            cv.layout.header_footer = header.to_owned();
            let (comparison, _) = compare(&cv, &format!("Requirements\n- {job}\n"));
            assert_eq!(comparison.keywords[0].in_cv, want, "{header}: {job}");
        }
    }

    #[test]
    fn a_language_is_spoken_and_not_cooked() {
        for (cv, want) in [
            ("Skills\nFrench, Italian and Japanese cuisine", false),
            ("Skills\nAdvanced French pastry", false),
            ("Skills\nFrench, Italian and Japanese", true),
            ("Skills\nFrench (B2), Italian (native)", true),
            ("Skills\nCooking, fluent French", true),
            ("Languages\nFrench", true),
        ] {
            let cv = from_text(&format!("Ana Ruiz\n\n{cv}")).unwrap();
            let (comparison, _) = compare(&cv, "Requirements\n- Fluent French\n");
            assert_eq!(comparison.keywords[0].in_cv, want, "{}", cv.text);
        }
    }

    #[test]
    fn a_general_form_in_the_cv_is_named_next_to_what_is_missing() {
        let general = |cv: &str, job: &str| {
            let (comparison, _) = compare(&from_text(cv).unwrap(), job);
            let keyword = &comparison.keywords[0];
            (keyword.in_cv, keyword.general.clone())
        };
        let job = "Requirements\n- Full driving licence\n";
        assert_eq!(
            general("I have a Driving licence and a car.", job),
            (false, Some("Driving licence".into()))
        );
        assert_eq!(general("Full driving licence.", job), (true, None));
        assert_eq!(general("I like cars.", job), (false, None));
        assert_eq!(
            general("MSc in Physics.", "Requirements\n- An MBA\n"),
            (false, Some("MSc".into()))
        );
    }

    #[test]
    fn plural_short_and_joined_forms_match() {
        let (matched, missing) = lists(
            "Ana Ruiz\n\nSkills\nB.Sc. Nursing. Gave IV fluids. K8s, CI pipelines and a frontend in JS. Wound dressings.",
            "Requirements\n- Bachelor's degree\n- Intravenous therapy\n- Kubernetes, continuous integration and JavaScript\n- Experience with front-end work and wound care\n",
        );
        assert_eq!(missing, Vec::<String>::new());
        assert_eq!(matched.len(), 7, "{matched:?}");
    }

    #[test]
    fn unlisted_skills_are_possible_and_descriptions_are_nothing() {
        let job = "What you need:\n- Experience with crop rotation planning, kiln maintenance and different types of customers\n- Knowledge of power, senior leaders and our brand\n- Fluent English, and Salesforce\n";
        let (comparison, _) = compare(
            &from_text("Potter. Kiln maintenance. Salesforce.").unwrap(),
            job,
        );
        let terms = |confidence| -> Vec<(&str, bool)> {
            comparison
                .keywords
                .iter()
                .filter(|keyword| keyword.confidence == confidence)
                .map(|keyword| (keyword.term.as_str(), keyword.in_cv))
                .collect()
        };
        assert_eq!(terms(CvConfidence::Clear), [("Salesforce", true)]);
        assert_eq!(
            terms(CvConfidence::Possible),
            [
                ("crop rotation planning", false),
                ("kiln maintenance", true),
                ("English", false)
            ]
        );
        assert_eq!(
            comparison.coverage,
            Some(100),
            "a guess never counts against a CV"
        );
        assert!(
            comparison
                .advice
                .contains("less sure about the possible ones")
        );
        // Nothing is left to ask when the CV has every possible term, or there is none.
        for (cv, job) in [
            (
                "Kiln maintenance. Crop rotation planning. Fluent English.",
                job,
            ),
            ("Cook", "Requirements\n- Salesforce"),
        ] {
            let (comparison, _) = compare(&from_text(cv).unwrap(), job);
            assert!(!comparison.advice.contains("less sure"), "{cv}");
        }
    }

    #[test]
    fn one_of_several_choices_is_enough() {
        let job = "Requirements\n- Python, Java or Ruby\n- Docker and Terraform\n";
        let (matched, missing) = lists("Java and Docker", job);
        assert_eq!(matched, ["Java", "Docker"]);
        assert_eq!(missing, ["Terraform"]);
        let (matched, missing) = lists(
            "BSc Biology",
            "Requirements\nDegree in biology, chemistry or a related field, and first aid",
        );
        assert_eq!(
            (matched, missing),
            (vec!["biology".to_owned()], vec!["first aid".to_owned()])
        );
        let (comparison, _) = compare(&from_text("Cook").unwrap(), job);
        assert_eq!(comparison.keywords[0].alternatives, ["Java", "Ruby"]);
    }

    #[test]
    fn advice_never_says_to_add_what_is_not_true() {
        let (comparison, found) =
            compare(&from_text("Cook").unwrap(), "You must have a CSCS card.");
        assert!(
            comparison
                .advice
                .contains("If one does not apply to you, leave it out")
        );
        assert!(comparison.advice.contains("A third to a half is common"));
        assert!(
            found
                .unwrap()
                .fix
                .contains("Never add something you do not have")
        );
    }

    #[test]
    fn a_text_without_skills_says_so() {
        let (comparison, found) = compare(&from_text("Cook").unwrap(), "We are a friendly place.");
        assert_eq!(comparison.keywords, []);
        assert_eq!(found.unwrap().check.code, "job_text_unclear");
    }

    /// Never say that someone has a qualification their CV does not show.
    #[test]
    fn another_qualification_of_the_same_kind_is_missing() {
        for (cv, job, missing) in [
            ("MSc Finance", "MBA required", vec!["MBA"]),
            (
                "HGV Class 2 driver",
                "HGV Class 1 is essential",
                vec!["HGV Class 1"],
            ),
            ("CELTA, 2019", "You must have a DELTA", vec!["DELTA"]),
            (
                "TIG welding",
                "Requirements\n- MIG and TIG welding",
                vec!["MIG"],
            ),
            ("Uses ASL", "BSL is essential", vec!["BSL"]),
            ("OSHA 10 card", "OSHA 30 required", vec!["OSHA 30"]),
            (
                "Drove a forklift",
                "Forklift licence required",
                vec!["Forklift licence"],
            ),
            ("Master's degree", "MBA required", vec!["MBA"]),
            ("MBA", "Master's degree required", vec![]),
            ("MIG and TIG", "Welding is essential", vec![]),
        ] {
            assert_eq!(lists(cv, job).1, missing, "{cv}: {job}");
        }
    }

    #[test]
    fn narrower_forms_are_listed_apart() {
        let (matched, missing) = lists(
            "Cook",
            "Requirements\n- MIG and TIG welding\n- OSHA 10, and OSHA 30",
        );
        assert_eq!(matched, Vec::<String>::new());
        assert_eq!(missing, ["MIG", "TIG welding", "OSHA 10", "OSHA 30"]);
    }

    #[test]
    fn a_term_keeps_every_group_it_belongs_to() {
        let job = "Requirements\n- Strong Python\n- Python or R\n- R or SAS\n";
        assert_eq!(
            lists("Python", job),
            (vec!["Python".to_owned()], vec!["SAS".to_owned()])
        );
        // R is enough for both choices, and Python is also asked for by itself.
        assert_eq!(
            lists("R", job),
            (vec!["R".to_owned()], vec!["Python".to_owned()])
        );
        assert_eq!(lists("Cook", job).1, ["Python", "R", "SAS"]);
    }

    #[test]
    fn a_choice_counts_although_one_was_named_before() {
        let both = |job: &str| {
            for cv in ["Python", "Java"] {
                assert_eq!(lists(cv, job).1, Vec::<String>::new(), "{cv}: {job}");
            }
        };
        both("You will build services in Python.\nRequirements:\nPython or Java\n");
        both("You will build services in Python.\nRequirements: Python or Java\n");
        both("What you will do\n- Build services in Python\nRequirements\n- Python or Java\n");
        both("Requirements\n- Python or Java\nWhat you will do\n- Build services in Python\n");
        // Asked for by itself, it is no option.
        for job in [
            "Requirements\n- Python\n- Python or Java\n",
            "Requirements\n- Python or Java\n- Python\n",
            "Python is required.\nPython or Java is preferred.\n",
        ] {
            assert_eq!(lists("Java", job).1, ["Python"], "{job}");
            assert_eq!(lists("Python", job).1, Vec::<String>::new(), "{job}");
        }
    }

    #[test]
    fn the_sign_of_a_language_stays() {
        for job in [
            "Requirements\n- C#\n",
            "Requirements\n* C#\n",
            "Requirements\n- **C#**\n",
            "Requirements\nC#\n",
            "## Requirements ##\n- C#\n",
            "## Required: C# ##\n",
            "## Required: C#\n",
        ] {
            let (matched, missing) = lists("C# developer", job);
            assert_eq!((matched, missing), (vec!["C#".to_owned()], vec![]), "{job}");
            assert_eq!(lists("C developer", job).1, ["C#"], "{job}");
        }
        let job = "Requirements\n- Python, Java or C#\n";
        assert_eq!(lists("C# developer", job).1, Vec::<String>::new());
        assert_eq!(lists("C developer", job).1, ["Python", "Java", "C#"]);
    }

    #[test]
    fn a_grade_is_no_language() {
        for job in [
            "Requirements\n- GCSE Maths at grade C or above\n",
            "Requirements\n- Maths and English GCSE, C or above\n",
        ] {
            let (_, missing) = lists("Cook", job);
            assert!(!missing.contains(&"C".to_owned()), "{job}: {missing:?}");
        }
    }

    /// The general form is only named next to what it does not show.
    #[test]
    fn the_general_form_follows_the_same_rule() {
        for (cv, job, general) in [
            (
                "Driving licence",
                "Full driving licence",
                Some("Driving licence"),
            ),
            ("Full UK driving licence", "Driving licence", None),
            ("Welding", "TIG welding", Some("Welding")),
            ("MIG welding", "TIG welding", Some("MIG welding")),
            ("TIG welding", "Welding", None),
            ("Master's degree", "An MBA", Some("Master's degree")),
            ("MSc", "An MBA", Some("MSc")),
        ] {
            let job = format!("Requirements\n- {job}\n");
            let (comparison, _) = compare(&from_text(cv).unwrap(), &job);
            let keyword = &comparison.keywords[0];
            assert_eq!(keyword.general.as_deref(), general, "{cv}: {job}");
            assert!(!(keyword.in_cv && keyword.general.is_some()), "{cv}: {job}");
        }
    }
}
