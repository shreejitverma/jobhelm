//! Reading a job text: what it asks of the person, and how sure that is.
//!
//! A list with noise in it makes people doubt themselves, so a term has to earn its place.
//! Known terms in the parts that describe the work are clear. Broad words, abbreviations, and
//! phrases after words such as "experience with" are only possible. Everything about the
//! employer, pay, benefits, and the law is left out.

use super::patterns::{GIVEN, NEEDED, NO, NO_NEED, NOT_NEEDED, PART_END};
use super::posting_words::{
    ASIDE, ASKING, BRANCHES, BROAD_CUES, CUES, ENDS, FIELDS, NOT_SKILLS, PARTS, Part, SKILL_NOUNS,
    TEAMWORK, TOO_BROAD, VAGUE,
};
use crate::dictionary::is_common;
use crate::model::{CvConfidence, CvImportance};
use crate::terms::{self, FoundTerm, TermKind};
use crate::words::{Token, fold, key, tokens, without_closing_marks};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Longest job text read; the rest is not looked at. Postings are far shorter.
const MAX_JOB_BYTES: usize = 200_000;
const MAX_TERMS: usize = 60;

/// Something the job text asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Ask {
    pub term: String,
    /// The key under which the CV may have it.
    pub key: String,
    /// The entry in the shared list, when it is there.
    pub known: Option<FoundTerm>,
    /// The subject of a degree, and not only a word.
    pub is_field: bool,
    pub importance: CvImportance,
    pub confidence: CvConfidence,
    /// How often the job text names it.
    pub mentions: u32,
    /// Terms with the same number are alternatives: "Java or C#".
    pub choices: BTreeSet<usize>,
    /// It is also asked for by itself, and no less strongly, so that an alternative is not
    /// enough. "You will use Python" asks for less than "Required: Python or Java".
    pub alone: bool,
}

/// A line of the text, with what it is about.
struct Line<'a> {
    text: &'a str,
    part: Part,
    listed: bool,
}

/// What a job text asks for, in the order it does.
pub(super) fn asks(job: &str) -> Vec<Ask> {
    let mut end = job.len().min(MAX_JOB_BYTES);
    while !job.is_char_boundary(end) {
        end -= 1;
    }
    let lines = read_lines(&job[..end]);
    let employers = employers(&lines);
    let own_names = own_names(&lines);
    let mut out: Vec<Ask> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    // How strongly each is asked for by itself.
    let mut alone: Vec<Option<CvImportance>> = Vec::new();
    let mut choices = 0;
    for line in lines.iter().filter(|line| line.part != Part::Ignored) {
        for sentence in sentences(line.text) {
            let folded = fold(&sentence);
            let about_else = ASIDE.iter().any(|aside| folded.contains(aside))
                || line.part == Part::Opening && !ASKING.iter().any(|word| folded.contains(word));
            if about_else {
                continue;
            }
            let importance = importance(&folded, line.part);
            let mut terms = sentence_terms(&sentence, importance, line.listed);
            terms.retain(|term| {
                let name = fold(&term.text);
                // What the employer names while it talks about itself is its own, unless it is
                // a skill that everyone knows.
                !employers.contains(name.trim_end_matches("'s"))
                    && (term.known.is_some() || !own_names.contains(&name))
            });
            terms.sort_by_key(|term| term.start);
            let groups = choices_in(&sentence, &terms, &mut choices);
            for (term, choice) in terms.into_iter().zip(groups) {
                let id = term
                    .known
                    .map_or_else(|| key(&term.text), |known| format!("={}", known.form));
                match index.get(&id) {
                    Some(&at) => {
                        let ask = &mut out[at];
                        ask.importance = ask.importance.min(importance);
                        // Work in accounting is enough when the text asks for that too. A word that
                        // is not in the list says too little by itself.
                        ask.is_field = if ask.known.is_some() {
                            ask.is_field && term.is_field
                        } else {
                            ask.is_field || term.is_field
                        };
                        ask.confidence = ask.confidence.min(term.confidence);
                        ask.mentions = ask.mentions.saturating_add(1);
                        ask.choices.extend(choice);
                        if choice.is_none() {
                            alone[at] =
                                Some(alone[at].map_or(importance, |one| one.min(importance)));
                        }
                    }
                    None if out.len() < MAX_TERMS => {
                        index.insert(id, out.len());
                        alone.push(choice.is_none().then_some(importance));
                        out.push(Ask {
                            key: key(&term.text),
                            term: term.text,
                            known: term.known,
                            is_field: term.is_field,
                            importance,
                            confidence: term.confidence,
                            mentions: 1,
                            choices: choice.into_iter().collect(),
                            alone: false,
                        });
                    }
                    None => {}
                }
            }
        }
    }
    for (ask, alone) in out.iter_mut().zip(alone) {
        ask.alone = alone.is_some_and(|alone| alone <= ask.importance);
    }
    out
}

/// Gives every line its part. When the text has headings, what stands before the first is
/// about the employer.
fn read_lines(job: &str) -> Vec<Line<'_>> {
    let mut part = Part::Opening;
    let mut lines = Vec::new();
    let mut bullet_alone = false;
    let mut has_parts = false;
    for raw in job.lines() {
        let raw = raw.trim();
        let text = raw
            .trim_start_matches([
                '-', '*', '\u{2022}', '\u{b7}', '\u{25cf}', '\u{2013}', ' ', '#',
            ])
            .trim_end_matches(['*', ' ']);
        // "## Skills ##" closes its heading, and the sign of "C#" is its own.
        let text = if raw.starts_with('#') {
            without_closing_marks(text).trim_end_matches(['*', ' '])
        } else {
            text
        };
        if text.is_empty() {
            // Some boards put the bullet on a line of its own.
            bullet_alone |= !raw.is_empty();
            continue;
        }
        let marked = raw.starts_with(['-', '\u{2022}', '\u{b7}', '\u{25cf}', '\u{2013}'])
            || (raw.starts_with('*') && !raw.starts_with("**"));
        let listed = marked || bullet_alone;
        bullet_alone = false;
        let named = if listed { None } else { part_heading(text) };
        let has_content = text
            .split_once(':')
            .is_some_and(|(_, rest)| !rest.trim().is_empty());
        match named {
            Some(named) if !has_content => {
                part = named;
                has_parts |= matches!(part, Part::Required | Part::Work | Part::Preferred);
            }
            // "Salary: 35,000" is about its own line, and the next one may ask for something.
            named => lines.push(Line {
                text,
                part: named.unwrap_or(part),
                listed,
            }),
        }
    }
    for line in &mut lines {
        if line.part == Part::Opening && !has_parts {
            line.part = Part::Work;
        }
    }
    lines
}

/// The part a heading line starts, if the line is a heading that tells.
fn part_heading(line: &str) -> Option<Part> {
    let label = line.split_once(':').map_or(line, |(label, _)| label).trim();
    let words = label.split_whitespace().count();
    // "We are looking for a cook who is:" leads a list, however long it is.
    let leads_a_list = line.ends_with(':');
    let label = if leads_a_list {
        label.rsplit(['.', '!', '?']).next().unwrap_or(label).trim()
    } else {
        label
    };
    let words = if leads_a_list { words.min(10) } else { words };
    if words > 10 || label.ends_with(['.', ',', ';']) {
        return None;
    }
    let after = line.split_once(':').map(|(_, rest)| rest.trim());
    let folded = fold(label);
    let found = PARTS
        .iter()
        .find(|(_, names)| names.iter().any(|name| folded.contains(name)))
        .map(|&(part, _)| part);
    // "About Brightwell" is about an employer, and "About the role" was found above.
    let about = folded.starts_with("about ") || folded.starts_with("who is ");
    let found = found.or(about.then_some(Part::Ignored))?;
    // "Experience with children" asks for something, and "Experience" is a heading.
    let asks =
        CUES.iter().any(|cue| folded.contains(cue)) && after.is_none_or(|rest| !rest.is_empty());
    let starts_big = label.chars().next().is_some_and(|c| !c.is_lowercase());
    // "MBA required" asks for something too.
    let holds_terms = found != Part::Ignored
        && after.is_none()
        && terms::find(label)
            .iter()
            .any(|term| !term.broad && !term.doubtful);
    (starts_big && !asks && !holds_terms).then_some(found)
}

/// Names the employer uses for itself and its products: "At Brightwell, we", "Brightwell is a".
/// "Proficient at Excel" names no employer, so only the lines about the employer count, and the
/// start of any other line.
fn employers(lines: &[Line<'_>]) -> HashSet<String> {
    const BEFORE: &[&str] = &["at", "about", "join", "joining", "why"];
    const AFTER: &[&str] = &["is", "was", "has", "exists", "builds", "makes", "helps"];
    let mut out = HashSet::new();
    for line in lines {
        let about_employer = matches!(line.part, Part::Opening | Part::Ignored);
        let tokens = tokens(line.text);
        let word = |token: &Token| &line.text[token.start..token.end];
        for (index, pair) in tokens.windows(2).enumerate() {
            let (first, second) = (word(&pair[0]), word(&pair[1]));
            let together = line.text[pair[0].end..pair[1].start]
                .chars()
                .all(|c| c == ' ');
            let introduced = (about_employer || index == 0)
                && BEFORE.contains(&fold(first).as_str())
                && second.starts_with(char::is_uppercase);
            let described = about_employer
                && index == 0
                && first.starts_with(char::is_uppercase)
                && AFTER.contains(&fold(second).as_str());
            let name = match (together && introduced, described) {
                (true, _) => fold(second),
                (_, true) => fold(first),
                _ => continue,
            };
            out.insert(name.strip_suffix("'s").unwrap_or(&name).to_owned());
        }
    }
    out
}

/// Words with capitals in the lines about the employer, such as the names of its products.
fn own_names(lines: &[Line<'_>]) -> HashSet<String> {
    lines
        .iter()
        .filter(|line| matches!(line.part, Part::Opening | Part::Ignored))
        .flat_map(|line| {
            tokens(line.text)
                .into_iter()
                .map(|token| &line.text[token.start..token.end])
                .filter(|word| word.starts_with(char::is_uppercase))
                .map(fold)
        })
        .collect()
}

/// Cuts a line into sentences, and not inside "Node.js", "B.Sc.", or "e.g. Excel".
///
/// A sentence far longer than people write is cut too. What a word means depends on the words
/// around it, so a text from a stranger that never ends a sentence would take very long.
pub(super) fn sentences(line: &str) -> Vec<String> {
    const LONGEST: usize = 1_000;
    let mut out: Vec<String> = Vec::new();
    let pieces = line
        .split_inclusive(['.', ';', '!', '?'])
        .flat_map(|piece| split_long(piece, LONGEST));
    for piece in pieces {
        match out.last_mut() {
            Some(last)
                if last.ends_with('.')
                    && last.len() < LONGEST
                    && (!piece.starts_with(' ')
                        || piece.trim_start().starts_with(char::is_lowercase)
                        || ["e.g.", "i.e.", "etc.", "U.S.", "inc.", "vs."]
                            .iter()
                            .any(|short| last.ends_with(short))) =>
            {
                last.push_str(piece);
            }
            _ => out.push(piece.to_owned()),
        }
    }
    out
}

/// Cuts text into parts of about `longest` bytes, after a space where there is one.
fn split_long(mut text: &str, longest: usize) -> Vec<&str> {
    let mut out = Vec::new();
    while text.len() > longest {
        let end = text.floor_char_boundary(longest);
        let cut = text[..end].rfind(' ').map_or(end, |space| space + 1);
        let (part, rest) = text.split_at(cut);
        out.push(part);
        text = rest;
    }
    out.push(text);
    out
}

fn importance(folded: &str, part: Part) -> CvImportance {
    let says = |words: &[&str]| words.iter().any(|word| folded.contains(word));
    let bonus = says(&[
        "preferred",
        "a plus",
        "desirable",
        "nice to have",
        "ideally",
        "bonus",
        "advantage",
        "would be great",
        "beneficial",
        "not essential",
        "not required",
    ]);
    if bonus || part == Part::Preferred {
        CvImportance::Preferred
    } else if part == Part::Required
        || says(&[
            "must ",
            "required",
            "essential",
            "you have",
            "you need",
            "mandatory",
        ])
    {
        CvImportance::Required
    } else {
        CvImportance::Mentioned
    }
}

/// A term in a sentence.
struct Term {
    text: String,
    known: Option<FoundTerm>,
    is_field: bool,
    confidence: CvConfidence,
    start: usize,
    end: usize,
}

/// Known terms, fields of study, then phrases after a cue, then abbreviations.
fn sentence_terms(sentence: &str, importance: CvImportance, listed: bool) -> Vec<Term> {
    let asked = importance != CvImportance::Mentioned;
    let folded = fold_same_length(sentence);
    // "Work closely with Product Marketing and Payroll" names teams.
    let teams = (!asked)
        .then(|| TEAMWORK.iter().filter_map(|words| folded.find(words)).min())
        .flatten()
        .unwrap_or(sentence.len());
    let mut out: Vec<Term> = terms::find(sentence)
        .into_iter()
        .filter(|term| term.start < teams)
        // "Work with Product Management and Design", by the capitals.
        .filter(|term| {
            let named_team = term.kind == TermKind::Skill
                && sentence[term.start..].starts_with(char::is_uppercase)
                && sentence[term.start..term.end].contains(char::is_lowercase)
                && folded[..term.start].contains("with ");
            asked || !named_team
        })
        // "Baltimore, MD" is a place, and "BS 5839" a standard.
        .filter(|term| {
            let is_meant = match &sentence[term.start..term.end] {
                "BA" | "BS" | "MA" | "MD" | "MS" => says_degree(&folded, term),
                "AR" => !sentence[..term.start].ends_with(", "),
                _ => true,
            };
            !term.doubtful || asked && is_meant
        })
        .filter(|term| !term.broad || asked && is_asked_for(&folded, term, listed))
        .map(|term| Term {
            text: sentence[term.start..term.end].to_owned(),
            known: Some(term),
            is_field: false,
            confidence: if term.broad || term.doubtful {
                CvConfidence::Possible
            } else {
                CvConfidence::Clear
            },
            start: term.start,
            end: term.end,
        })
        .collect();
    out.retain_mut(|term| {
        let need = need(&folded, term.start, term.end);
        if need == Need::Unsure {
            term.confidence = CvConfidence::Possible;
        }
        need != Need::Waived
    });
    let tokens = tokens(sentence);
    let mut fields = fields_of_study(sentence, &tokens);
    fields.retain(|(start, end)| need(&folded, *start, *end) != Need::Waived);
    for term in &mut out {
        term.is_field = fields.contains(&(term.start, term.end))
            && term
                .known
                .is_some_and(|known| known.kind == TermKind::Skill);
    }
    let mut add = |start: usize, end: usize, confidence: CvConfidence, is_field: bool| {
        let overlaps = out.iter().any(|term| start < term.end && term.start < end);
        if !overlaps {
            out.push(Term {
                text: sentence[start..end].to_owned(),
                known: None,
                is_field,
                confidence,
                start,
                end,
            });
        }
    };
    for (start, end) in fields {
        let confidence = match need(&folded, start, end) {
            Need::Unsure => CvConfidence::Possible,
            Need::Asked | Need::Waived => CvConfidence::Clear,
        };
        add(start, end, confidence, true);
    }
    if !asked {
        return out;
    }
    for (start, end) in phrases(sentence, &tokens, listed) {
        if need(&folded, start, end) != Need::Waived {
            add(start, end, CvConfidence::Possible, false);
        }
    }
    for token in &tokens {
        if is_abbreviation(sentence, token) && need(&folded, token.start, token.end) != Need::Waived
        {
            add(token.start, token.end, CvConfidence::Possible, false);
        }
    }
    out
}

/// True when the clause around a term has the word "degree".
fn says_degree(folded: &str, term: &FoundTerm) -> bool {
    clause(folded, term.start, term.end).contains("degree")
}

/// The words around a place in a sentence, up to the next comma, colon, or bracket.
fn clause(folded: &str, start: usize, end: usize) -> &str {
    let ends = [',', ';', ':', '(', ')'];
    let first = folded[..start].rfind(ends).map_or(0, |at| at + 1);
    let last = folded[end..].find(ends).map_or(folded.len(), |at| end + at);
    &folded[first..last]
}

/// Whether a sentence asks for something that it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    Asked,
    /// Something is not needed, and it may be this.
    Unsure,
    Waived,
}

/// Finds out whether the part of a sentence around a term says that it is not needed: "a degree is
/// not required", "you do not need a car", "no licence, card, or degree required", or "we will
/// train you in first aid".
fn need(folded: &str, start: usize, end: usize) -> Need {
    let first = PART_END
        .find_iter(&folded[..start])
        .last()
        .map_or(0, |found| found.end());
    let last = PART_END
        .find(&folded[end..])
        .map_or(folded.len(), |found| end + found.end());
    let (part, start, end) = (&folded[first..last], start - first, end - first);
    let has_verb = |text: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|word| VERBS.contains(&word))
    };
    if let Some(given) = GIVEN.find_iter(&part[..start]).last() {
        let next = part[end..].split_whitespace().next();
        if !has_verb(&part[given.end()..start]) && !next.is_some_and(|word| VERBS.contains(&word)) {
            return Need::Waived;
        }
    }
    let (named, is_plural) =
        if let Some(not) = NOT_NEEDED.find(part).filter(|not| not.start() >= end) {
            let rest = part[end..not.start()].trim_end_matches(" which");
            (rest, not.as_str().starts_with("are"))
        } else if let Some(not) = NO_NEED.find_iter(&part[..start]).last() {
            if has_verb(&part[not.end()..start]) {
                return Need::Unsure;
            }
            (&part[not.end()..], false)
        } else if let Some(no) = NO.find_iter(&part[..start]).last()
            && let Some(needed) = NEEDED.find(part)
        {
            (&part[no.end()..needed.start()], false)
        } else {
            return Need::Asked;
        };
    let named = named.trim_matches([' ', ',', '(']);
    let words = || named.split_whitespace();
    let is_one = !named.contains(',') && !words().any(|word| word == "and");
    let is_list = is_one || words().any(|word| word == "or") || is_plural && !named.contains(',');
    if is_list && !has_verb(named) && !named.contains('(') {
        Need::Waived
    } else {
        Need::Unsure
    }
}

/// Words that show that a part of a sentence says something new.
const VERBS: &[&str] = &[
    "are", "be", "can", "do", "has", "have", "is", "must", "need", "to", "we", "will", "you",
];

/// Lower case, with every position kept.
fn fold_same_length(text: &str) -> String {
    text.chars()
        .map(|c| {
            let small = c.to_lowercase().next().unwrap_or(c);
            if small.len_utf8() == c.len_utf8() {
                small
            } else {
                c
            }
        })
        .collect()
}

/// True when the words around a broad term make it something to have: "strong leadership
/// skills", "experience in retail", or a short list item of its own.
fn is_asked_for(folded: &str, term: &FoundTerm, listed: bool) -> bool {
    let (before, after) = (&folded[..term.start], &folded[term.end..]);
    let after = after.trim_start();
    let is_named = [
        "skill",
        "experience",
        "abilit",
        "knowledge",
        "background",
        "expertise",
        "proficien",
        "certif",
        "qualif",
    ]
    .iter()
    .any(|word| after.starts_with(word));
    // The cue may stand a few words back, in a list: "experience in sales, retail or hospitality".
    let near: String = before
        .chars()
        .rev()
        .take(70)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let is_cued = CUES.iter().chain(BROAD_CUES).any(|cue| {
        near.rfind(cue).is_some_and(|at| {
            let between = &near[at + cue.len()..];
            between.split_whitespace().count() <= 7
        })
    });
    let words = folded.split_whitespace().count();
    is_named || is_cued || (listed && words <= 5) || words <= 3
}

/// Words that can stand between a degree and its field.
const JOINS: &[&str] = &[
    "a",
    "an",
    "and",
    "any",
    "another",
    "arts",
    "as",
    "class",
    "discipline",
    "field",
    "first",
    "honors",
    "honours",
    "hons",
    "ideally",
    "in",
    "of",
    "or",
    "other",
    "preferably",
    "preferred",
    "related",
    "relevant",
    "required",
    "science",
    "second",
    "similar",
    "subject",
    "such",
    "the",
    "upper",
];
const DEGREES: &[&str] = &[
    "degree",
    "degrees",
    "bachelor's",
    "bachelors",
    "bachelor",
    "master's",
    "masters",
    "master",
    "phd",
    "bsc",
    "msc",
    "diploma",
];

/// "Degree in biology, chemistry or a related field".
pub(super) fn fields_of_study(sentence: &str, tokens: &[Token]) -> Vec<(usize, usize)> {
    let word =
        |index: usize| fold(&sentence[tokens[index].start..tokens[index].end]).replace('.', "");
    let engineering = (0..tokens.len()).rfind(|&index| word(index) == "engineering");
    let before_engineering = |index: usize| engineering.is_some_and(|last| index < last);
    let is_degree = |index: usize| {
        let word = word(index);
        let has_dots = sentence[tokens[index].start..tokens[index].end].contains('.');
        // "360-degree feedback"
        let is_angle = index > 0
            && sentence[tokens[index - 1].start..tokens[index - 1].end]
                .bytes()
                .all(|byte| byte.is_ascii_digit());
        DEGREES.contains(&word.as_str()) && !is_angle
            || has_dots && matches!(word.as_str(), "ba" | "bs" | "ma" | "ms")
    };
    let Some(degree) = (0..tokens.len()).find(|&index| is_degree(index)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut index = degree + 1;
    // The list of fields ends where the sentence turns to experience.
    while index < tokens.len()
        // "Ana Ruiz, BSc, Marketing Manager"
        && !(out.is_empty() && sentence[tokens[index - 1].end..tokens[index].start].contains([',', '|', '-']))
        && ![
            "experience",
            "years",
            "with",
            "plus",
            "equivalent",
            "combination",
        ]
        .contains(&word(index).as_str())
    {
        let longest = (index..tokens.len().min(index + 3)).rev().find(|&last| {
            let phrase = fold(&sentence[tokens[index].start..tokens[last].end]);
            FIELDS.contains(&phrase.as_str())
                // "Electrical, Mechanical, or Computer Engineering"
                || (before_engineering(last) && BRANCHES.contains(&phrase.as_str()))
        });
        let next = |last: usize| (last + 1 < tokens.len()).then(|| word(last + 1));
        let is_skill = |last: usize| next(last).is_some_and(|word| word.starts_with("skill"));
        match longest {
            // "Bachelor's degree and communication skills"
            Some(last) if is_skill(last) => break,
            Some(last) => {
                out.push((tokens[index].start, tokens[last].end));
                index = last;
            }
            None => {
                let here = word(index);
                let joins = JOINS.contains(&here.as_str())
                    || is_degree(index)
                    || here.bytes().all(|byte| byte.is_ascii_digit())
                    // "Degree in clinical psychology"
                    || matches!(word(index - 1).as_str(), "in" | "of");
                if !joins {
                    break;
                }
            }
        }
        index += 1;
    }
    out
}

/// Capitals such as "JCAHO" or "HAZWOPER", when nothing says they are something else.
fn is_abbreviation(sentence: &str, token: &Token) -> bool {
    let word = &sentence[token.start..token.end];
    let letters = word.chars().filter(|c| c.is_alphabetic()).count();
    let capitals = word.chars().filter(|c| c.is_uppercase()).count();
    let shouting = sentence.chars().filter(|c| c.is_uppercase()).count() * 2
        > sentence.chars().filter(|c| c.is_alphabetic()).count();
    let plain = word
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '&');
    (3..=8).contains(&word.len())
        && plain
        && letters >= 2
        && capitals == letters
        && !shouting
        && !NOT_SKILLS.contains(&word)
}

/// The things named after a cue, such as "experience with crop insurance and grain storage",
/// and short list items that are a name on their own.
fn phrases(sentence: &str, tokens: &[Token], listed: bool) -> Vec<(usize, usize)> {
    let folded: Vec<String> = tokens
        .iter()
        .map(|token| fold(&sentence[token.start..token.end]))
        .collect();
    let mut out = Vec::new();
    for cue in CUES {
        let words: Vec<&str> = cue.split(' ').collect();
        for at in 0..folded.len().saturating_sub(words.len()) {
            if folded[at..].iter().zip(&words).all(|(a, b)| a == b) {
                named_after(sentence, tokens, &folded, at + words.len(), &mut out);
            }
        }
    }
    if listed && out.is_empty() && tokens.len() <= 4 {
        named_after(sentence, tokens, &folded, 0, &mut out);
    }
    out
}

fn named_after(
    sentence: &str,
    tokens: &[Token],
    folded: &[String],
    from: usize,
    out: &mut Vec<(usize, usize)>,
) {
    let mut first: Option<usize> = None;
    let mut close = |first: &mut Option<usize>, last: usize| {
        let Some(start) = first.take() else {
            return;
        };
        let telling = |index: &usize| !VAGUE.contains(&folded[*index].as_str());
        let (Some(start), Some(last)) =
            ((start..=last).find(telling), (start..=last).rfind(telling))
        else {
            return;
        };
        if last - start < 4 && names_a_skill(&folded[start..=last]) {
            out.push((tokens[start].start, tokens[last].end));
        }
    };
    for index in from..tokens.len() {
        let word = folded[index].as_str();
        let gap = if index > from {
            &sentence[tokens[index - 1].end..tokens[index].start]
        } else {
            ""
        };
        if gap.contains([',', '/', '(', ')', ':', '\u{2013}', '\u{2014}']) {
            close(&mut first, index - 1);
        }
        let opens = index == from && matches!(word, "a" | "an" | "the" | "our" | "your");
        if matches!(word, "and" | "or") {
            close(&mut first, index.saturating_sub(1));
        } else if ENDS.contains(&word) && !opens {
            close(&mut first, index.saturating_sub(1));
            return;
        } else if !ENDS.contains(&word) && first.is_none() {
            first = Some(index);
        }
    }
    if let Some(last) = tokens.len().checked_sub(1) {
        close(&mut first, last);
    }
}

/// True for a phrase that ends in a skill, and for a single word that is rare enough to be one.
fn names_a_skill(words: &[String]) -> bool {
    let Some(last) = words.last() else {
        return false;
    };
    if words.len() == 1 {
        let rare = last.len() >= 6 && last.chars().all(char::is_alphabetic) && !is_common(last);
        return (rare || SKILL_NOUNS.contains(&last.as_str()))
            && !TOO_BROAD.contains(&last.as_str());
    }
    SKILL_NOUNS.contains(&last.as_str())
}

/// Gives the same number to terms that are alternatives: neighbours joined only by commas,
/// slashes, and "or", as in "Java, Go or C#" and "biology, chemistry or a related field".
fn choices_in(sentence: &str, terms: &[Term], count: &mut usize) -> Vec<Option<usize>> {
    let mut out = vec![None; terms.len()];
    let mut first = 0;
    let mut says_or = false;
    for index in 0..terms.len() {
        let next = terms
            .get(index + 1)
            .map_or(sentence.len(), |term| term.start);
        let after = fold(sentence.get(terms[index].end..next).unwrap_or_default());
        let words: Vec<&str> = after
            .split(|c: char| !c.is_alphabetic())
            .filter(|word| !word.is_empty())
            .collect();
        let goes_on =
            index + 1 < terms.len() && words.iter().all(|word| matches!(*word, "or" | "a" | "an"));
        says_or |= if goes_on {
            words.contains(&"or")
        } else {
            words.first() == Some(&"or")
        };
        if goes_on {
            continue;
        }
        if says_or && index > first {
            *count += 1;
            out[first..=index].fill(Some(*count));
        }
        first = index + 1;
        says_or = false;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(job: &str) -> Vec<(String, CvConfidence, CvImportance)> {
        asks(job)
            .into_iter()
            .map(|ask| (ask.term, ask.confidence, ask.importance))
            .collect()
    }

    fn terms(job: &str) -> Vec<String> {
        listed(job).into_iter().map(|(term, _, _)| term).collect()
    }

    #[test]
    fn only_endless_sentences_are_cut() {
        assert_eq!(split_long("one two three", 20), ["one two three"]);
        assert_eq!(split_long("one two three", 8), ["one two ", "three"]);
        assert_eq!(
            split_long("\u{e9}\u{e9}\u{e9}", 3),
            ["\u{e9}", "\u{e9}", "\u{e9}"]
        );
        assert_eq!(split_long("", 3), [""]);
        // What a long list asks for is found on both sides of a cut.
        let job = format!(
            "Requirements\n- Python, {}Docker",
            "stock counts, ".repeat(100)
        );
        let found = terms(&job);
        assert!(found.contains(&"Python".to_owned()) && found.contains(&"Docker".to_owned()));
    }

    #[test]
    fn importance_comes_from_headings_and_words() {
        let found = listed(
            "About the role\nYou will use Tableau.\nRequirements\nPython\nSQL is a plus\nNice to have\nRust, Kafka\nBenefits\nFirst aid courses and counselling\n",
        );
        let found: Vec<(&str, CvImportance)> = found
            .iter()
            .map(|(term, _, importance)| (term.as_str(), *importance))
            .collect();
        assert_eq!(
            found,
            [
                ("Tableau", CvImportance::Mentioned),
                ("Python", CvImportance::Required),
                ("SQL", CvImportance::Preferred),
                ("Rust", CvImportance::Preferred),
                ("Kafka", CvImportance::Preferred),
            ]
        );
    }

    #[test]
    fn times_places_benefits_and_the_law_are_not_asked_for() {
        for line in [
            "Able to work CET or EST hours",
            "Based in Leeds, UK or NYC",
            "Travel across EMEA",
            "We offer dental insurance and a 401k",
            "Our counselling service and first aid courses are open to all",
            "Regardless of race, we welcome people who use sign language",
            "You must be a U.S. person under export control rules",
            "Experience with different types of power",
            "Knowledge of our brand and senior leaders",
            "Strong KPI and OKR focus",
            "A DUI conviction rules you out",
        ] {
            let job = format!("Requirements\n- {line}\n");
            let found = terms(&job);
            let allowed = ["counselling", "first aid", "dental"];
            assert!(
                found.iter().all(|term| allowed.contains(&term.as_str())),
                "{line}: {found:?}"
            );
        }
        let after = "Requirements\n- Excel\nWhat we offer\n- First aid training\n- Payroll advances\nEqual opportunity\nWe use Workday to ask about disability.\n";
        assert_eq!(terms(after), ["Excel"]);
    }

    #[test]
    fn the_employer_and_its_products_are_not_skills() {
        let job = "About Notion\nNotion is a place to write. Notion helps teams.\nRequirements\n- Experience with Notion and Figma\n- Proficient at Excel\n";
        assert_eq!(terms(job), ["Figma", "Excel"]);
        let job = "Requirements\n- Experience with Notion and Figma\n";
        assert_eq!(terms(job), ["Notion", "Figma"]);
    }

    #[test]
    fn the_opening_is_about_the_employer_unless_it_asks() {
        let job = "Brightwell makes payroll and CRM software.\nExperience with Salesforce is a plus.\nDuties\n- Answer calls about bookkeeping\n";
        assert_eq!(terms(job), ["Salesforce", "bookkeeping"]);
        // A short text without headings is all there is.
        assert_eq!(terms("Cook with HACCP knowledge wanted."), ["HACCP"]);
    }

    #[test]
    fn teams_to_work_with_are_not_skills() {
        let job = "Duties\n- Run payroll, and work closely with Product Marketing and Business Development\n";
        assert_eq!(terms(job), ["payroll"]);
        let job = "Duties\n- Work with Product Management and Design to build APIs in Python\n";
        assert_eq!(terms(job), ["Python"]);
    }

    #[test]
    fn broad_words_need_a_reason() {
        for (line, count) in [
            ("Strong leadership skills", 1),
            (
                "Keep senior leadership informed of progress each and every week",
                0,
            ),
            ("Five years in retail or hospitality", 2),
            (
                "We change how people think about healthcare and insurance for good",
                0,
            ),
            ("Mentoring", 1),
            ("Experience in audit", 1),
        ] {
            let found = listed(&format!("Requirements\n- {line}\n"));
            assert_eq!(found.len(), count, "{line}: {found:?}");
            assert!(
                found
                    .iter()
                    .all(|(_, confidence, _)| *confidence == CvConfidence::Possible)
            );
        }
    }

    #[test]
    fn fields_of_study_follow_a_degree() {
        assert_eq!(
            terms("Requirements\n- B.S. in Electrical, Mechanical, or Computer Engineering\n"),
            ["B.S", "Electrical", "Mechanical", "Computer Engineering"]
        );
        assert_eq!(
            terms(
                "Requirements\n- Degree in nursing or biology\n- Interest in history and physics\n"
            ),
            ["nursing", "biology"]
        );
    }

    #[test]
    fn what_is_not_needed_is_not_asked_for() {
        for (job, want) in [
            ("No CDL required", vec![]),
            ("You do not need a driving licence", vec![]),
            (
                "A degree in biology is not required, and Excel is",
                vec!["Excel"],
            ),
            ("No first aid, licence, or SQL required", vec![]),
            ("Python is not needed", vec![]),
            ("There is no travel. SQL is required", vec!["SQL"]),
            ("You don't need a CSCS card", vec![]),
            ("You don\u{2019}t need a CSCS card", vec![]),
            ("You do not need to have a CSCS card", vec![]),
            ("No forklift licence needed", vec![]),
            ("No CDL is required", vec![]),
            ("Python isn't required", vec![]),
            ("Python (not required)", vec![]),
            ("Python and SQL are not required", vec![]),
            (
                "A driving licence, which is not required, and Excel",
                vec!["Excel"],
            ),
            (
                "We'll train you in manual handling, first aid and medication administration",
                vec![],
            ),
            ("We will pay for your CDL", vec![]),
            (
                "We will pay for your CDL, and you must know SQL",
                vec!["SQL"],
            ),
        ] {
            let job = format!("Requirements\n- {job}\n");
            assert_eq!(terms(&job), want, "{job}");
        }
    }

    /// Words about something else that is not needed take nothing away.
    #[test]
    fn what_is_needed_stays_next_to_what_is_not() {
        use CvConfidence::{Clear, Possible};
        for (job, want) in [
            (
                "No experience needed, but a driving licence is required",
                vec![("driving licence", Clear)],
            ),
            (
                "There is no travel, and Excel is required",
                vec![("Excel", Possible)],
            ),
            (
                "No agencies, please - first aid certificate required",
                vec![("first aid", Clear)],
            ),
            (
                "Night shifts are not required and a CDL is required",
                vec![("CDL", Clear)],
            ),
            (
                "You do not need to be an expert in Python but must know SQL",
                vec![("Python", Possible), ("SQL", Clear)],
            ),
            (
                "Python is preferred but not required",
                vec![("Python", Clear)],
            ),
            (
                "SQL is essential, Python is not required",
                vec![("SQL", Clear)],
            ),
            (
                "Excel, and Python is not required",
                vec![("Excel", Possible)],
            ),
        ] {
            let found = listed(&format!("Requirements\n- {job}\n"));
            let found: Vec<(&str, CvConfidence)> = found
                .iter()
                .map(|(term, confidence, _)| (term.as_str(), *confidence))
                .collect();
            assert_eq!(found, want, "{job}");
        }
        let found = listed("Requirements\n- Python is preferred but not required\n");
        assert_eq!(found[0].2, CvImportance::Preferred);
    }

    #[test]
    fn two_letters_ask_for_a_degree_only_next_to_the_word() {
        for (job, want) in [
            ("Work on site at our Cambridge, MA engineering lab", vec![]),
            (
                "Requirements\n- Based in Baltimore, MD or Boston, MA\n",
                vec![],
            ),
            ("Requirements\n- Fit alarms to BS 5839\n", vec![]),
            (
                "Requirements\n- BA degree in history\n",
                vec!["BA", "history"],
            ),
            ("Requirements\n- M.S. in biology\n", vec!["M.S", "biology"]),
        ] {
            assert_eq!(terms(job), want, "{job}");
        }
    }

    #[test]
    fn unknown_abbreviations_are_only_possible() {
        let found = listed(
            "Requirements\n- Current HAZWOPER and JKLM training, or willing to start it ASAP\nDuties\n- File the QRST form\n",
        );
        let names: Vec<&str> = found.iter().map(|(term, _, _)| term.as_str()).collect();
        assert_eq!(names, ["HAZWOPER", "JKLM"]);
        assert!(
            found
                .iter()
                .all(|(_, confidence, _)| *confidence == CvConfidence::Possible)
        );
    }

    #[test]
    fn a_bullet_on_its_own_line_marks_the_next() {
        assert_eq!(
            terms("Requirements\n-\nForklift licence\n\n-\nMentoring\n"),
            ["Forklift licence", "Mentoring"]
        );
    }

    #[test]
    fn a_huge_job_text_is_cut_at_a_character() {
        for start in ["", "a"] {
            assert_eq!(
                asks(&format!("{start}{}", "\u{e9}".repeat(MAX_JOB_BYTES))),
                []
            );
        }
    }

    #[test]
    fn lines_that_look_like_headings_are_told_apart() {
        let part = |line: &str| part_heading(line);
        for (line, expected) in [
            ("Requirements", Some(Part::Required)),
            ("Requirements:", Some(Part::Required)),
            ("Requirements: Excel", Some(Part::Required)),
            ("requirements", None),
            ("Requirements.", None),
            ("Requirements,", None),
            (
                "What you will need to do this job well here",
                Some(Part::Required),
            ),
            ("What you will need to do this job well with us here", None),
            (
                "We run nine shops in the north of England. We are seeking a cook who is:",
                Some(Part::Required),
            ),
            ("About Brightwell", Some(Part::Ignored)),
            ("About the role", Some(Part::Work)),
            ("Who is Brightwell?", Some(Part::Ignored)),
            ("MBA required", None),
            ("Dental insurance benefits", Some(Part::Ignored)),
            ("Experience with children", None),
            ("Experience with children:", Some(Part::Required)),
            ("Experience with children: two years", None),
            ("Harrowgate Care", None),
        ] {
            assert_eq!(part(line), expected, "{line}");
        }
    }

    #[test]
    fn employers_are_named_in_a_few_ways() {
        let skills = "Requirements\n- Experience with Figma and Excel\n";
        for about in [
            "At Figma, we draw.",
            "Join Figma today.",
            "Figma is a tool.",
            "Why Figma? It is fun.",
            "We love it at Figma.",
        ] {
            assert_eq!(terms(&format!("{about}\n{skills}")), ["Excel"], "{about}");
        }
        for other in [
            "We draw.",
            "People like to look at the sky.",
            "We draw in Figma.",
        ] {
            assert_eq!(
                terms(&format!("{other}\n{skills}")),
                ["Figma", "Excel"],
                "{other}"
            );
        }
        let in_duties = "Duties\n- At Figma, you will draw\n- Figma is used all day, and you should be good at Excel\n";
        assert_eq!(terms(in_duties), ["Excel"]);
        let plain = "Duties\n- Figma is used all day\n- Good at Excel\n";
        assert_eq!(terms(plain), ["Figma", "Excel"]);
    }

    #[test]
    fn sentences_end_where_they_should() {
        for (line, count) in [
            ("Uses Node.js and a B.Sc. in physics", 1),
            ("Tools, e.g. Excel", 1),
            ("Know Excel. Know Word", 2),
            ("Know Excel; Know Word", 2),
            ("Know Excel! and Word", 2),
            ("Know Excel. and Word", 1),
        ] {
            let found = sentences(line);
            assert_eq!(found.len(), count, "{found:?}");
            assert_eq!(found.concat(), line);
        }
    }

    #[test]
    fn markers_of_lists_are_seen_and_bold_text_is_not_one() {
        for (line, listed) in [
            ("- Mentoring", true),
            ("\u{2022} Mentoring", true),
            ("* Mentoring", true),
            ("-\n\nMentoring", true),
            ("**Mentoring**", false),
            ("Mentoring", false),
            ("\nMentoring", false),
        ] {
            let lines = read_lines(line);
            assert_eq!(
                (lines[0].text, lines[0].listed),
                ("Mentoring", listed),
                "{line}"
            );
        }
        let lines = read_lines("-\nfirst\nsecond");
        assert_eq!((lines[0].listed, lines[1].listed), (true, false));
    }

    #[test]
    fn a_list_without_end_is_cut() {
        let letters = || "BCDFGHJK".chars();
        let names: Vec<String> = letters()
            .flat_map(|a| {
                letters().map(move |b| format!("- Current Q{a}{b}Z certificate and papers"))
            })
            .collect();
        assert_eq!(names.len(), 64);
        assert_eq!(
            asks(&format!("Requirements\n{}", names.join("\n"))).len(),
            MAX_TERMS
        );
    }

    #[test]
    fn capitals_decide_what_is_an_abbreviation() {
        let is = |sentence: &str| -> Vec<String> {
            tokens(sentence)
                .iter()
                .filter(|token| is_abbreviation(sentence, token))
                .map(|token| sentence[token.start..token.end].to_owned())
                .collect()
        };
        assert_eq!(
            is("hold a current JKLM card and a 4XYZ9 or X&YZ pass"),
            ["JKLM", "4XYZ9", "X&YZ"]
        );
        for none in [
            "hold a JK or a JKLMNOPQR card today",
            "hold a JkLM card today",
            "hold an A12 card today",
            "MUST HOLD A JKLM CARD",
            "work in the UTC and CET zones",
        ] {
            assert_eq!(is(none), Vec::<String>::new(), "{none}");
        }
        // Half of the letters or fewer are capitals in a normal sentence.
        assert_eq!(is("JKLM abcd"), ["JKLM"]);
        assert_eq!(is("JKLM abc"), Vec::<String>::new());
    }

    #[test]
    fn a_phrase_has_to_name_a_skill() {
        for (line, found) in [
            (
                "Experience with the kiln maintenance of ovens",
                vec!["kiln maintenance"],
            ),
            ("Experience with a kiln maintenance plan", vec![]),
            ("Experience with our people", vec![]),
            (
                "Knowledge of glasswork and maintenance",
                vec!["glasswork", "maintenance"],
            ),
            ("Knowledge of planning", vec![]),
            ("Knowledge of letterpress", vec!["letterpress"]),
            ("Knowledge of things", vec![]),
            ("Experience with very old big red kiln maintenance", vec![]),
            ("Experience with old big red kiln maintenance", vec![]),
            (
                "Experience with big red kiln maintenance",
                vec!["big red kiln maintenance"],
            ),
            (
                "Experience with kiln repair (glass), crane dispatch",
                vec!["kiln repair", "crane dispatch"],
            ),
        ] {
            assert_eq!(terms(&format!("Requirements\n- {line}\n")), found, "{line}");
        }
        // A short item stands on its own only in a list.
        assert_eq!(
            terms("Requirements\n- Kiln maintenance\n"),
            ["Kiln maintenance"]
        );
        assert_eq!(
            terms("Requirements\nkiln maintenance\n"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn only_neighbours_joined_by_or_are_alternatives() {
        for (line, groups) in [
            ("Python, Java or Ruby", "1 1 1"),
            ("Python and Java", "- -"),
            ("Python, Java", "- -"),
            ("Python or similar", "-"),
            ("Python or Java, and Docker or Terraform", "1 1 2 2"),
            ("Docker, and Python or Java", "- 1 1"),
        ] {
            let found: Vec<String> = asks(&format!("Requirements\n- {line}\n"))
                .iter()
                .map(|ask| {
                    assert_eq!(ask.alone, ask.choices.is_empty());
                    ask.choices
                        .first()
                        .map_or("-".to_owned(), ToString::to_string)
                })
                .collect();
            assert_eq!(found.join(" "), groups, "{line}");
        }
    }

    #[test]
    fn a_list_of_fields_ends_at_experience_and_needs_a_degree() {
        for (line, found) in [
            (
                "Degree in biology with experience in history",
                vec!["biology"],
            ),
            (
                "Degree in biology, or a combination of education and physics",
                vec!["biology"],
            ),
            ("Degree in computer science", vec!["computer science"]),
            (
                "Degree in supply chain management",
                vec!["supply chain management"],
            ),
            (
                "Degree in electrical or civil engineering",
                vec!["electrical", "civil engineering"],
            ),
            ("Degree in electrical things", vec![]),
            ("Interest in biology", vec![]),
        ] {
            assert_eq!(terms(&format!("Requirements\n- {line}\n")), found, "{line}");
        }
    }

    #[test]
    fn a_label_with_content_is_only_about_its_line() {
        assert_eq!(
            terms("Electrician\nSalary: 35,000\nYou must have a CSCS card and 18th Edition."),
            ["CSCS card", "18th Edition"]
        );
        for label in [
            "Bonus: up to 10%",
            "Benefits: first aid courses",
            "Location: Leeds",
            "Schedule: Monday to Friday",
            "Equity: yes",
        ] {
            let job = format!("Requirements\n- Excel\n{label}\nYou need Figma\n");
            let found = listed(&job);
            let found: Vec<(&str, CvImportance)> = found
                .iter()
                .map(|(term, _, importance)| (term.as_str(), *importance))
                .collect();
            assert_eq!(
                found,
                [
                    ("Excel", CvImportance::Required),
                    ("Figma", CvImportance::Required)
                ],
                "{label}"
            );
        }
        // On a line of its own a label still starts a part.
        assert_eq!(
            terms("Requirements\n- Excel\nBenefits:\nFirst aid courses\n"),
            ["Excel"]
        );
        assert_eq!(
            terms("Requirements: Excel\nNice to have: Figma\n"),
            ["Excel", "Figma"]
        );
    }

    #[test]
    fn small_differences_in_wording_matter() {
        for (job, found) in [
            // Teams in the duties, and a skill in the requirements.
            ("Duties\n- Partner with payroll and bookkeeping\n", vec![]),
            (
                "Requirements\n- Partner with teams that use Python\n",
                vec!["Python"],
            ),
            // One broad word on a line of its own.
            ("Requirements\nMentoring\n", vec!["Mentoring"]),
            (
                "Requirements\n- Degree in engineering, electrical or other\n",
                vec!["engineering"],
            ),
            (
                "Requirements\n- Degree: supply chain management\n",
                vec!["supply chain management"],
            ),
            (
                "Requirements\n- Experience with kiln maintenance the way we like it\n",
                vec!["kiln maintenance"],
            ),
        ] {
            assert_eq!(terms(job), found, "{job}");
        }
    }
}
