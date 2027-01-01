//! Comparing a CV with a job text.

use super::checks::{self, JOB_TERMS_MISSING, JOB_TEXT_UNCLEAR};
use super::document::{Document, Section};
use super::posting::{Ask, asks, fields_of_study, sentences};
use super::posting_words::FIELDS;
use crate::model::{CvConfidence, CvImportance, CvJobMatch, CvKeyword};
use crate::terms::{self, FoundTerm};
use crate::words::{fold, key, phrases, tokens};
use std::collections::{BTreeSet, HashSet};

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
        .filter(|(_, found)| matches!(found, Found::Clear))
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
                Found::Clear | Found::Nothing => term.confidence,
            },
            in_cv: matches!(found, Found::Clear),
            mentions: term.mentions,
            general: match found {
                Found::Unclear(said) => said.clone(),
                Found::Clear | Found::Nothing => None,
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
    Clear,
    /// It may be there: what the CV says instead, when that helps.
    Unclear(Option<String>),
    /// Nothing in the CV could be it.
    Nothing,
}

const DEGREES: &[&str] = &["bachelor's degree", "master's degree", "doctorate"];

/// What a CV says, for asking whether it shows a term.
struct Evidence {
    text: String,
    /// Known terms, and whether each is there without a doubt.
    known: Vec<(FoundTerm, bool)>,
    written: HashSet<String>,
    /// Subjects of degrees, and words that may be one.
    studied: HashSet<String>,
    maybe_studied: HashSet<String>,
}

impl Evidence {
    fn new(document: &Document<'_>) -> Self {
        let cv = document.cv;
        let text = format!("{}\n{}", cv.text, cv.layout.header_footer);
        let breaks: Vec<usize> = text.match_indices('\n').map(|(at, _)| at).collect();
        let known: Vec<(FoundTerm, bool)> = terms::find(&text)
            .into_iter()
            .map(|term| {
                let line = breaks.partition_point(|&at| at < term.start);
                let start = line.checked_sub(1).map_or(0, |line| breaks[line] + 1);
                let is_clear = line >= document.lines.len()
                    || is_clear(document, line, &term, &text[start..term.start]);
                (term, is_clear)
            })
            .collect();
        let mut written = HashSet::new();
        phrases(&text, &tokens(&text), |key, _, _| {
            written.insert(key.to_owned());
        });
        let mut evidence = Self {
            known,
            written,
            studied: HashSet::new(),
            maybe_studied: HashSet::new(),
            text,
        };
        let with_degree: HashSet<usize> = evidence
            .known
            .iter()
            .filter(|(term, is_clear)| *is_clear && DEGREES.contains(&term.name))
            .map(|(term, _)| breaks.partition_point(|&at| at < term.start))
            .collect();
        for (index, line) in document.lines.iter().enumerate() {
            let text = match line.text.split_once(':') {
                Some((_, rest)) if line.heading => rest,
                _ if line.heading => continue,
                _ => line.text,
            };
            let in_education = document.section_of(index) == Section::Education;
            evidence.read_subjects(text, with_degree.contains(&index), in_education);
        }
        evidence
    }

    /// Finds the subjects of degrees in a line. A school's name is no subject: "London School of
    /// Economics".
    fn read_subjects(&mut self, line: &str, has_degree: bool, in_education: bool) {
        const SCHOOLS: &[&str] = &[
            "academy",
            "college",
            "faculty",
            "institute",
            "polytechnic",
            "school",
            "university",
        ];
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
                    .map(|(start, end)| subject(&key(&sentence[start..end]))),
            );
            // "Biology degree"
            let word = |at: usize| fold(&sentence[tokens[at].start..tokens[at].end]);
            if let Some(degree) = (0..tokens.len()).find(|&at| word(at) == "degree") {
                let before = (degree.saturating_sub(3)..degree)
                    .map(|first| &sentence[tokens[first].start..tokens[degree - 1].end])
                    .find(|phrase| FIELDS.contains(&fold(phrase).as_str()));
                self.studied
                    .extend(before.map(|phrase| subject(&key(phrase))));
            }
        }
    }

    fn of(&self, asked: &Ask) -> Found {
        if asked.is_field {
            let asked = subject(&asked.key);
            return if self.studied.contains(&asked) {
                Found::Clear
            } else if self.maybe_studied.contains(&asked) {
                Found::Unclear(None)
            } else {
                Found::Nothing
            };
        }
        let Some(term) = &asked.known else {
            return if self.written.contains(&asked.key) {
                Found::Clear
            } else {
                Found::Nothing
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
        if self
            .known
            .iter()
            .any(|(found, is_clear)| *is_clear && shows(found))
        {
            return Found::Clear;
        }
        // Another form of the same thing can be all that the person wrote about it.
        let related = self
            .known
            .iter()
            .filter(|(found, _)| found.name == term.name);
        related
            .map(|(found, _)| said(found))
            .next()
            .map_or(Found::Nothing, |said| {
                let is_same = said.eq_ignore_ascii_case(&asked.term);
                Found::Unclear((!is_same).then_some(said))
            })
    }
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

/// True when a term in a line of the CV is surely meant. `before` is what the line says before it.
fn is_clear(document: &Document<'_>, line: usize, term: &FoundTerm, before: &str) -> bool {
    /// Words next to a language that someone speaks, and not to a kitchen or a school.
    const SPOKEN: &[&str] = &[
        "advanced",
        "basic",
        "beginner",
        "bilingual",
        "conversational",
        "fluent",
        "fluently",
        "intermediate",
        "language",
        "languages",
        "native",
        "proficient",
        "speak",
        "speaker",
        "speaking",
        "spoken",
        "written",
    ];
    let text = document.lines[line].text;
    let section = document.section_of(line);
    let words = || {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
    };
    // A name at the top can hold any word: "Ruby Patel".
    let is_name = line == 0
        && document.lines.len() > 1
        && words().count() <= 4
        && words().all(|word| word.starts_with(char::is_uppercase));
    if is_name {
        return false;
    }
    if term.is_language {
        return matches!(section, Section::Languages | Section::Skills)
            || words().any(|word| SPOKEN.contains(&fold(word).as_str()));
    }
    if term.doubtful && DEGREES.contains(&term.name) && section == Section::Education {
        // "Boston, MA" is a place.
        let before = before.trim_start_matches(['-', ' ']);
        return term.name == "bachelor's degree" || before.is_empty() || before.ends_with(": ");
    }
    !term.doubtful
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
    let mut advice = match coverage {
        None => "JobHelm is not sure what this job text asks for, so it does not compare the two. Read the text yourself for what matters most.".to_owned(),
        Some(_) => format!(
            "Your CV shows {shown} of the {all} things JobHelm picked out of the job text. A third to a half is common, and in one large sample a higher share did not bring more interviews. {}",
            if missing.is_empty() {
                "Check that each one is easy to see."
            } else {
                "The missing ones start with what the job stresses most. If you have it, show it, in the job text's own words. If you do not have it, leave it out."
            }
        ),
    };
    let unsure = keywords
        .iter()
        .any(|keyword| keyword.confidence == CvConfidence::Possible && !keyword.in_cv);
    if unsure {
        advice.push_str(" JobHelm is less sure about the possible ones. Skip any that do not sound like part of the job.");
    }
    let found = (coverage.is_some_and(|share| share < LOW_COVERAGE) && !missing.is_empty()).then(|| {
        let list = missing.iter().take(5).copied().collect::<Vec<_>>().join(", ");
        checks::Found::new(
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
            ("Ana Ruiz\nBA in Education, 2010", "Education"),
            (
                "Ana Ruiz\n\nEducation\nBSc Maths, University of Leeds, 2010",
                "Mathematics",
            ),
            ("Ana Ruiz\n\nEducation: BA English, 2010", "English"),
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
        assert_eq!(missing, ["education", "psychology", "sociology"]);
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
                "has",
            ),
            (
                "Education\nBS Kinesiology, Ohio State University, 2014",
                "Bachelor's degree",
                "has",
            ),
            (
                "Education\nUniversity of Leeds, BA, 2012",
                "Bachelor's degree",
                "has",
            ),
            ("Education\nDegree: BA", "Bachelor's degree", "has"),
            (
                "Education\nMS Computer Science, Ohio State University",
                "Master's degree",
                "has",
            ),
            (
                "Education\nMA History, University of Leeds",
                "Master's degree",
                "has",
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
                "missing",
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
                "missing",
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
                "missing",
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
            "B.Sc. Nursing. Gave IV fluids. K8s, CI pipelines and a frontend in JS. Wound dressings.",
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
