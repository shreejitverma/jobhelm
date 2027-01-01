//! Comparing a CV with a job text.

use super::checks::{Found, JOB_TERMS_MISSING, JOB_TEXT_UNCLEAR};
use super::document::{Document, Section};
use super::posting::{Ask, asks, fields_of_study, sentences};
use super::posting_words::FIELDS;
use crate::model::{CvConfidence, CvImportance, CvJobMatch, CvKeyword};
use crate::terms;
use crate::words::{fold, key, phrases, tokens};
use std::collections::{BTreeSet, HashSet};

/// Below this share of the terms, in percent, a finding points to the lists. The usual share is
/// about a third, so most people should not see it.
const LOW_COVERAGE: u32 = 20;

/// Compares the two, and adds a finding when there is something to do.
pub(super) fn compare(document: &Document<'_>, job: &str) -> (CvJobMatch, Option<Found>) {
    let cv = document.cv;
    let wanted = asks(job);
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
    let known = terms::find(&text);
    let mut written = HashSet::new();
    phrases(&text, &tokens(&text), |key, _, _| {
        written.insert(key.to_owned());
    });
    let studied = studied(document);
    let has = |term: &Ask| match &term.known {
        _ if term.is_field => studied.contains(&term.key),
        Some(asked) => known.iter().any(|term| term.shows(asked)),
        None => written.contains(&term.key),
    };
    let general = |term: &Ask| {
        let asked = term
            .known
            .as_ref()
            .filter(|_| !term.is_field && !has(term))?;
        let said = known.iter().find(|said| asked.shows(said))?;
        let words: Vec<&str> = text[said.start..said.end].split_whitespace().collect();
        Some(words.join(" "))
    };
    let chosen: BTreeSet<usize> = wanted
        .iter()
        .filter(|term| has(term))
        .flat_map(|term| term.choices.iter().copied())
        .collect();

    let mut keywords: Vec<CvKeyword> = wanted
        .iter()
        .map(|term| CvKeyword {
            term: term.term.clone(),
            importance: term.importance,
            confidence: term.confidence,
            in_cv: has(term),
            mentions: term.mentions,
            general: general(term),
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

/// The subjects of the degrees in the CV. A heading such as "Education" is none, and neither are
/// "communication skills" or English at school.
fn studied(document: &Document<'_>) -> HashSet<String> {
    const DEGREES: &[&str] = &["bachelor's degree", "master's degree", "doctorate"];
    const BEFORE_DEGREES: &[&str] = &[
        "GCSEs",
        "A levels",
        "GED",
        "BTEC",
        "NVQ",
        "high school diploma",
    ];
    let mut out = HashSet::new();
    for (index, line) in document.lines.iter().enumerate() {
        let text = match line.text.split_once(':') {
            Some((_, rest)) if line.heading => rest,
            _ if line.heading => continue,
            _ => line.text,
        };
        for sentence in sentences(text) {
            let known = terms::find(&sentence);
            let names = |list: &[&str]| known.iter().any(|term| list.contains(&term.name));
            let tokens = tokens(&sentence);
            if document.section_of(index) == Section::Education {
                if !names(BEFORE_DEGREES) {
                    phrases(&sentence, &tokens, |key, _, _| {
                        out.insert(key.to_owned());
                    });
                }
                continue;
            }
            let word = |at: usize| fold(&sentence[tokens[at].start..tokens[at].end]);
            let degree = (0..tokens.len())
                .find(|&at| matches!(word(at).as_str(), "degree" | "diploma" | "graduate"));
            if degree.is_none() && !names(DEGREES) {
                continue;
            }
            out.extend(
                fields_of_study(&sentence, &tokens)
                    .into_iter()
                    .map(|(start, end)| key(&sentence[start..end])),
            );
            // "Biology degree"
            if let Some(degree) = degree {
                let before = (degree.saturating_sub(3)..degree)
                    .map(|first| &sentence[tokens[first].start..tokens[degree - 1].end])
                    .find(|phrase| FIELDS.contains(&fold(phrase).as_str()));
                out.extend(before.map(key));
            }
        }
    }
    out
}

/// The share of clear terms the CV has, and what to do about the rest.
fn summarise(keywords: Vec<CvKeyword>) -> (CvJobMatch, Option<Found>) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::from_text;
    use crate::model::CvText;

    fn compare(cv: &CvText, job: &str) -> (CvJobMatch, Option<Found>) {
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
                "Ana Ruiz\n\nEducation\nHistory, University of Leeds, 2010",
                "History",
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
        // An MSc is no general form of an MBA.
        assert_eq!(
            general("MSc in Physics.", "Requirements\n- An MBA\n"),
            (false, None)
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
            ("Kiln maintenance. Crop rotation planning. English.", job),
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
            ("MIG welding", "TIG welding", None),
            ("TIG welding", "Welding", None),
            ("Master's degree", "An MBA", Some("Master's degree")),
            ("MSc", "An MBA", None),
        ] {
            let job = format!("Requirements\n- {job}\n");
            let (comparison, _) = compare(&from_text(cv).unwrap(), &job);
            let keyword = &comparison.keywords[0];
            assert_eq!(keyword.general.as_deref(), general, "{cv}: {job}");
            assert!(!(keyword.in_cv && keyword.general.is_some()), "{cv}: {job}");
        }
    }
}
