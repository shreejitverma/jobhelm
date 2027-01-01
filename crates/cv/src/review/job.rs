//! Comparing a CV with a job text.

use super::checks::{Found, JOB_TERMS_MISSING, JOB_TEXT_UNCLEAR};
use crate::model::{CvImportance, CvJobMatch, CvKeyword, CvText};
use crate::terms;
use crate::words::{Token, fold, key, phrases, tokens};
use std::collections::{HashMap, HashSet};

/// Longest job text read; the rest is not looked at. Postings are far shorter.
const MAX_JOB_BYTES: usize = 200_000;
const MAX_TERMS: usize = 60;
/// Below this share of the terms, in percent, a finding points to the lists. The usual share is
/// about a third, so most people should not see it.
const LOW_COVERAGE: u32 = 20;

/// What the lines under a heading of a job text are about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Required,
    Preferred,
    Work,
    /// Pay, benefits, and the company: nothing here is asked of the person.
    Ignored,
}

const PARTS: [(Part, &[&str]); 4] = [
    (
        Part::Preferred,
        &[
            "nice to have",
            "nice-to-have",
            "preferred",
            "desirable",
            "desired",
            "bonus",
            "good to have",
            "a plus",
            "advantageous",
            "ideally",
            "it would be great",
            "extra credit",
            "beneficial",
            "optional",
        ],
    ),
    (
        Part::Ignored,
        &[
            "benefits",
            "what we offer",
            "we offer",
            "perks",
            "about us",
            "about the company",
            "who we are",
            "our company",
            "our values",
            "compensation",
            "salary",
            "pay range",
            "equal opportunit",
            "diversity",
            "how to apply",
            "what you'll get",
            "what you will get",
            "why join",
            "why work",
            "our culture",
            "privacy",
            "rewards",
            "what's in it for you",
            "application process",
            "about our",
            "interview process",
        ],
    ),
    (
        Part::Required,
        &[
            "requirement",
            "required",
            "qualification",
            "essential",
            "must have",
            "must-have",
            "what you need",
            "what you'll need",
            "what you will need",
            "who you are",
            "about you",
            "you have",
            "you'll have",
            "your profile",
            "your experience",
            "your background",
            "skills",
            "what we're looking for",
            "what we are looking for",
            "we are looking for",
            "we're looking for",
            "experience",
            "what you bring",
            "what you'll bring",
            "person specification",
            "minimum",
            "ideal candidate",
            "looking for",
            "criteria",
        ],
    ),
    (
        Part::Work,
        &[
            "responsibilit",
            "duties",
            "the role",
            "what you'll do",
            "what you will do",
            "job description",
            "your role",
            "day to day",
            "day-to-day",
            "about the job",
            "key tasks",
            "overview",
            "summary",
            "the job",
        ],
    ),
];

/// Words that ask for something in running text, before the thing itself.
const CUES: &[&str] = &[
    "experience with",
    "experience of",
    "experience in",
    "experience using",
    "experience working with",
    "knowledge of",
    "understanding of",
    "proficiency in",
    "proficiency with",
    "proficient in",
    "proficient with",
    "proficient at",
    "skilled in",
    "skilled at",
    "familiar with",
    "familiarity with",
    "trained in",
    "qualified in",
    "certified in",
    "certification in",
    "background in",
    "expertise in",
    "competent in",
    "confident with",
    "ability to use",
    "degree in",
];

/// Words that end a named thing.
const ENDS: &[&str] = &[
    "for",
    "to",
    "in",
    "at",
    "is",
    "are",
    "that",
    "which",
    "who",
    "including",
    "within",
    "on",
    "from",
    "by",
    "as",
    "when",
    "while",
    "will",
    "would",
    "be",
    "is",
    "preferred",
    "required",
    "desirable",
    "essential",
    "plus",
    "a",
    "an",
    "the",
    "you",
    "we",
    "our",
    "your",
    "etc",
    "through",
    "across",
    "because",
    "using",
    "with",
    "if",
    "under",
    "such",
    "similar",
    "equivalent",
    "related",
    "of",
];

/// Words that say nothing on their own, or only praise.
const VAGUE: &[&str] = &[
    "strong",
    "excellent",
    "good",
    "great",
    "proven",
    "solid",
    "deep",
    "basic",
    "advanced",
    "relevant",
    "similar",
    "various",
    "other",
    "modern",
    "new",
    "best",
    "high",
    "high-quality",
    "fast-paced",
    "working",
    "work",
    "environment",
    "environments",
    "team",
    "teams",
    "people",
    "role",
    "roles",
    "tools",
    "tool",
    "systems",
    "system",
    "software",
    "practices",
    "practice",
    "principles",
    "concepts",
    "industry",
    "field",
    "sector",
    "setting",
    "settings",
    "area",
    "areas",
    "position",
    "company",
    "business",
    "customers",
    "clients",
    "experience",
    "skills",
    "skill",
    "knowledge",
    "understanding",
    "ability",
    "years",
    "year",
    "least",
    "minimum",
    "one",
    "two",
    "three",
    "more",
    "all",
    "some",
    "any",
    "least",
    "same",
    "own",
    "day",
    "products",
    "services",
    "things",
    "processes",
    "methods",
    "techniques",
    "equipment",
    "related",
];

/// Capitals that are not a skill.
const NOT_SKILLS: &[&str] = &[
    "US", "USA", "UK", "EU", "UAE", "NYC", "LA", "SF", "DC", "CV", "AM", "PM", "EST", "PST", "CST",
    "GMT", "UTC", "BST", "USD", "GBP", "EUR", "CAD", "AUD", "OTE", "PTO", "401K", "401k", "ID",
    "FAQ", "EEO", "EOE", "ASAP", "TBC", "TBD", "NA", "N/A", "OK", "LGBTQ", "LGBTQIA", "LGBT",
    "COVID", "COVID-19", "HQ", "CEO", "CTO", "CFO", "HR", "IT", "PDF",
];

/// A term the job text asks for.
struct Wanted {
    term: String,
    /// The key under which the CV may have it.
    key: String,
    /// The name in the shared list, when it is there.
    known: Option<&'static str>,
    importance: CvImportance,
    /// How often the job text names it.
    mentions: u32,
    /// Terms with the same number are alternatives: "Java or C#".
    choice: Option<usize>,
}

/// Compares the two, and adds a finding when there is something to do.
pub(super) fn compare(cv: &CvText, job: &str) -> (CvJobMatch, Option<Found>) {
    let wanted = wanted(job);
    if wanted.is_empty() {
        let found = Found::new(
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
    let text = format!("{}\n{}", cv.text, cv.layout.header_footer);
    let known: HashSet<&str> = terms::find(&text).iter().map(|term| term.name).collect();
    let mut written = HashSet::new();
    phrases(&text, &tokens(&text), |key, _, _| {
        written.insert(key.to_owned());
    });
    let has = |term: &Wanted| match term.known {
        Some(name) => known.contains(name),
        None => written.contains(&term.key),
    };
    let chosen: HashSet<usize> = wanted
        .iter()
        .filter(|term| has(term))
        .filter_map(|term| term.choice)
        .collect();

    let mut keywords: Vec<CvKeyword> = wanted
        .iter()
        .map(|term| CvKeyword {
            term: term.term.clone(),
            importance: term.importance,
            in_cv: has(term),
            mentions: term.mentions,
            alternatives: wanted
                .iter()
                .filter(|other| {
                    term.choice.is_some() && other.choice == term.choice && other.key != term.key
                })
                .map(|other| other.term.clone())
                .collect(),
        })
        .zip(&wanted)
        .filter(|(keyword, term)| {
            keyword.in_cv || term.choice.is_none_or(|choice| !chosen.contains(&choice))
        })
        .map(|(keyword, _)| keyword)
        .collect();
    keywords.sort_by_key(|keyword| (std::cmp::Reverse(stress(keyword)), keyword.importance));
    let missing: Vec<&str> = keywords
        .iter()
        .filter(|keyword| !keyword.in_cv)
        .map(|keyword| keyword.term.as_str())
        .collect();
    let (all, shown) = (keywords.len(), keywords.len() - missing.len());
    let coverage = u32::try_from(shown * 100 / all.max(1)).unwrap_or(100);
    let next = if missing.is_empty() {
        "Check that each one is easy to see."
    } else {
        "The missing ones start with what the job stresses most. If you have it, show it, in the job text's own words. If you do not have it, leave it out."
    };
    let advice = format!(
        "Your CV shows {shown} of the {all} things JobHelm picked out of the job text. A third to a half is common, and in one large sample a higher share did not bring more interviews. {next}"
    );
    let found = (coverage < LOW_COVERAGE && !missing.is_empty()).then(|| {
        let list = missing.iter().take(5).copied().collect::<Vec<_>>().join(", ");
        Found::new(
            JOB_TERMS_MISSING,
            format!("The job text stresses some things your CV does not mention. First among them: {list}."),
            "If you have it, show it, with where you used it. Never add something you do not have. Nobody needs all of it: a third to a half is common.",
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

/// The terms a job text asks for, strongest first wins when one appears twice.
fn wanted(job: &str) -> Vec<Wanted> {
    let mut end = job.len().min(MAX_JOB_BYTES);
    while !job.is_char_boundary(end) {
        end -= 1;
    }
    let mut part = Part::Work;
    let mut out: Vec<Wanted> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut choices = 0;
    for line in job[..end].lines() {
        let line = line
            .trim()
            .trim_start_matches(['-', '*', '\u{2022}', '\u{b7}', ' ', '#'])
            .trim_end_matches(['*', '#']);
        if line.is_empty() {
            continue;
        }
        if let Some(named) = part_heading(line) {
            part = named;
            if line
                .split_once(':')
                .is_none_or(|(_, rest)| rest.trim().is_empty())
            {
                continue;
            }
        }
        if part == Part::Ignored {
            continue;
        }
        for sentence in line
            .split_inclusive(['.', ';', '!', '?'])
            .fold(Vec::new(), join_abbreviations)
        {
            let importance = importance(&sentence, part);
            let mut terms = sentence_terms(&sentence, part);
            terms.sort_by_key(|(_, _, start, _)| *start);
            let groups = choices_in(&sentence, &terms, &mut choices);
            for ((term, known, _, _), choice) in terms.into_iter().zip(groups) {
                let id = known.map_or_else(|| key(&term), |name| format!("={name}"));
                match index.get(&id) {
                    Some(&at) => {
                        out[at].importance = out[at].importance.min(importance);
                        out[at].mentions = out[at].mentions.saturating_add(1);
                    }
                    None if out.len() < MAX_TERMS => {
                        index.insert(id, out.len());
                        out.push(Wanted {
                            key: key(&term),
                            term,
                            known,
                            importance,
                            mentions: 1,
                            choice,
                        });
                    }
                    None => {}
                }
            }
        }
    }
    out
}

/// `split_inclusive` also cuts inside "Node.js" and "B.Sc."; this puts such pieces back.
fn join_abbreviations(mut sentences: Vec<String>, piece: &str) -> Vec<String> {
    match sentences.last_mut() {
        Some(last) if last.ends_with('.') && !piece.starts_with(' ') => last.push_str(piece),
        _ => sentences.push(piece.to_owned()),
    }
    sentences
}

/// The part a heading line starts, if the line is one.
fn part_heading(line: &str) -> Option<Part> {
    let label = line.split_once(':').map_or(line, |(label, _)| label);
    if label.split_whitespace().count() > 7 || label.ends_with(['.', ',']) {
        return None;
    }
    let ends_heading = line.contains(':') || {
        let first = label.chars().next().is_some_and(char::is_uppercase);
        first
            && !label.contains(',')
            && terms::find(label).is_empty()
            && !label.chars().any(|c| c.is_ascii_digit())
    };
    let label = fold(label);
    let found = PARTS
        .iter()
        .find(|(_, names)| names.iter().any(|name| label.contains(name)))
        .map(|&(part, _)| part)?;
    // "Experience with children" asks for something, and "Experience" is a heading.
    let asks = CUES.iter().any(|cue| label.contains(cue)) && !line.trim_end().ends_with(':');
    (ends_heading && !asks).then_some(found)
}

fn importance(sentence: &str, part: Part) -> CvImportance {
    let sentence = fold(sentence);
    let says = |words: &[&str]| words.iter().any(|word| sentence.contains(word));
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

type Term = (String, Option<&'static str>, usize, usize);

/// Known terms, then things named after a cue, then abbreviations.
fn sentence_terms(sentence: &str, part: Part) -> Vec<Term> {
    let mut out: Vec<Term> = terms::find(sentence)
        .into_iter()
        .map(|term| {
            (
                sentence[term.start..term.end].to_owned(),
                Some(term.name),
                term.start,
                term.end,
            )
        })
        .collect();
    let overlaps = |out: &[Term], start: usize, end: usize| {
        out.iter()
            .any(|(_, _, other_start, other_end)| start < *other_end && *other_start < end)
    };
    let tokens = tokens(sentence);
    for (start, end) in cued(sentence, &tokens) {
        if !overlaps(&out, start, end) {
            out.push((sentence[start..end].to_owned(), None, start, end));
        }
    }
    if matches!(part, Part::Required | Part::Preferred) {
        let shouting = sentence.chars().filter(|c| c.is_uppercase()).count() * 2
            > sentence.chars().filter(|c| c.is_alphabetic()).count();
        for token in &tokens {
            let word = &sentence[token.start..token.end];
            let capitals = word.chars().filter(|c| c.is_uppercase()).count();
            let length = word.chars().count();
            let short_name = (2..=8).contains(&length) && capitals >= 2 && capitals * 2 >= length;
            if short_name
                && !shouting
                && !NOT_SKILLS.contains(&word)
                && !overlaps(&out, token.start, token.end)
            {
                out.push((word.to_owned(), None, token.start, token.end));
            }
        }
    }
    out
}

/// The things listed after a cue: "experience with wedding flowers, funeral work and displays".
fn cued(sentence: &str, tokens: &[Token]) -> Vec<(usize, usize)> {
    let folded: Vec<String> = tokens
        .iter()
        .map(|token| fold(&sentence[token.start..token.end]))
        .collect();
    let mut out = Vec::new();
    for cue in CUES {
        let words: Vec<&str> = cue.split(' ').collect();
        for at in 0..folded.len().saturating_sub(words.len()) {
            if !folded[at..].iter().zip(&words).all(|(a, b)| a == b) {
                continue;
            }
            named_after(sentence, tokens, &folded, at + words.len(), &mut out);
        }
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
        // "industry experience" and "various tools" name nothing.
        let telling = |index: &usize| !VAGUE.contains(&folded[*index].as_str());
        let (Some(start), Some(last)) =
            ((start..=last).find(telling), (start..=last).rfind(telling))
        else {
            return;
        };
        let letters = (start..=last)
            .map(|index| folded[index].len())
            .sum::<usize>();
        if last - start < 4 && letters >= 3 {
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
        if matches!(word, "and" | "or") {
            close(&mut first, index - 1);
        } else if ENDS.contains(&word)
            && !(index == from && matches!(word, "a" | "an" | "the" | "our" | "your"))
        {
            close(&mut first, index - 1);
            return;
        } else if !ENDS.contains(&word) && first.is_none() {
            first = Some(index);
        }
    }
    if let Some(last) = tokens.len().checked_sub(1) {
        close(&mut first, last);
    }
}

/// Gives the same number to terms that are alternatives: neighbours joined only by commas,
/// slashes, and "or", as in "Java, Go or C#" and "biology, chemistry or a related field".
fn choices_in(sentence: &str, terms: &[Term], count: &mut usize) -> Vec<Option<usize>> {
    let mut out = vec![None; terms.len()];
    let mut first = 0;
    let mut says_or = false;
    for index in 0..terms.len() {
        let next = terms.get(index + 1).map_or(sentence.len(), |term| term.2);
        let after = fold(sentence.get(terms[index].3..next).unwrap_or_default());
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
    use crate::from_text;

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
    fn plural_short_and_joined_forms_match() {
        let (matched, missing) = lists(
            "B.Sc. Nursing. Gave IV fluids. K8s, CI pipelines and a frontend in JS. Wound dressings.",
            "Requirements\n- Bachelor's degree\n- Intravenous therapy\n- Kubernetes, continuous integration and JavaScript\n- Experience with front-end work and wound care\n",
        );
        assert_eq!(missing, Vec::<String>::new());
        assert_eq!(matched.len(), 7, "{matched:?}");
    }

    #[test]
    fn unlisted_skills_are_found_after_a_cue() {
        let (matched, missing) = lists(
            "Florist. Wedding flowers and window displays.",
            "What you need:\n- Experience with wedding flowers, funeral tributes and window displays for shops\n",
        );
        assert_eq!(matched, ["wedding flowers", "window displays"]);
        assert_eq!(missing, ["funeral tributes"]);
    }

    #[test]
    fn importance_comes_from_headings_and_words() {
        let wanted = wanted(
            "About the role\nYou will use Tableau.\nRequirements\nPython\nSQL is a plus\nNice to have\nRust, Kafka\nBenefits\nFirst aid courses and counselling\n",
        );
        let found: Vec<(&str, CvImportance)> = wanted
            .iter()
            .map(|term| (term.term.as_str(), term.importance))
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
        assert!(comparison.advice.contains("If you have it, show it"));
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

    #[test]
    fn a_huge_job_text_is_cut_at_a_character() {
        let job = "é".repeat(MAX_JOB_BYTES);
        assert!(wanted(&job).is_empty());
    }
}
