//! Reviews of whole CVs: good ones score well, and every check finds what it is for.
//! Every person, employer, and phone number in the fixtures is invented.

#![allow(
    clippy::unwrap_used,
    reason = "a panic in a test is the failure report"
)]

use jobhelm_cv::{
    CvConfidence, CvFormat, CvGroup, CvImportance, CvLayout, CvReview, CvText, MAX_TEXT_CHARS,
    checks, from_text, read,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The year "present" stands for in these tests.
const THIS_YEAR: i16 = 2026;

fn review(cv: &CvText, job: Option<&str>) -> CvReview {
    jobhelm_cv::review(cv, job, THIS_YEAR, &[])
}

fn fixtures(folder: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(folder)
}

fn load(path: &Path) -> CvText {
    let bytes = std::fs::read(path).unwrap();
    read(&bytes, path.file_name().unwrap().to_str().unwrap()).unwrap()
}

fn good(name: &str) -> CvText {
    load(&fixtures("good").join(format!("{name}.md")))
}

fn codes(review: &CvReview) -> BTreeSet<&str> {
    review
        .findings
        .iter()
        .map(|finding| finding.code.as_str())
        .collect()
}

const GOOD: [(&str, u32); 5] = [
    ("nurse", 100),
    ("teacher", 100),
    ("electrician", 100),
    ("graduate", 100),
    ("engineer", 100),
];

#[test]
fn good_cvs_score_well_in_every_profession() {
    for (name, score) in GOOD {
        let review = review(&good(name), None);
        assert_eq!(review.score, score, "{name}: {:#?}", review.findings);
    }
}

/// Written in other styles than the five above, to catch checks that only fit those.
#[test]
fn ordinary_cvs_raise_no_false_alarms() {
    let mut count = 0;
    for entry in std::fs::read_dir(fixtures("ordinary")).unwrap() {
        let path = entry.unwrap().path();
        let review = review(&load(&path), None);
        let costly: Vec<&str> = review
            .findings
            .iter()
            .filter(|finding| finding.points > 0)
            .map(|finding| finding.code.as_str())
            .filter(|code| *code != "skills_heading_missing")
            .collect();
        assert!(costly.is_empty(), "{path:?}: {costly:?}");
        assert!(review.score >= 98, "{path:?}: {}", review.score);
        count += 1;
    }
    assert_eq!(count, 6);
}

#[test]
fn files_read_the_same_as_their_text() {
    for (file, name) in [
        ("nurse-browser.pdf", "nurse"),
        ("graduate-tex.pdf", "graduate"),
        ("teacher.docx", "teacher"),
    ] {
        let from_file = load(&fixtures("files").join(file));
        let review_of_file = review(&from_file, None);
        assert!(
            review_of_file.score >= 96,
            "{file}: {:#?}",
            review_of_file.findings
        );

        // Line breaks, bullets, and curly quotes may differ. The words and their order may not.
        let words = |text: &str| -> Vec<String> {
            text.replace('\u{2019}', "'")
                .split(|c: char| !c.is_alphanumeric())
                .filter(|word| word.chars().count() > 1)
                .map(str::to_lowercase)
                .collect()
        };
        assert_eq!(words(&from_file.text), words(&good(name).text), "{file}");
        let bullets = |text: &str| text.lines().filter(|line| line.starts_with("- ")).count();
        assert_eq!(
            bullets(&from_file.text),
            bullets(&good(name).text),
            "{file}"
        );
    }
}

#[test]
fn a_student_needs_no_heading_for_experience() {
    let student = |education: &str| {
        from_text(&format!(
            "Ana Ruiz\nana@example.com | 07700 900142\n\n{education}\n\nAwards\nDean's List, 2021 - 2024\n\nSkills\nPython, statistics and public speaking"
        ))
        .unwrap()
    };
    let missing = "experience_heading_missing";
    let with = student("Education\nBSc Biology, University of Leeds, 2021 - 2024");
    assert!(!codes(&review(&with, None)).contains(missing));
    assert!(codes(&review(&student("I like biology."), None)).contains(missing));
}

#[test]
fn two_digit_years_are_dates() {
    let cv = changed("September 2018 - February 2021", "Mar 19 - Jun 21");
    let found = review(&cv, None);
    assert!(
        codes(&found).contains("date_short_year"),
        "{:?}",
        codes(&found)
    );
    assert!(!codes(&found).contains("dates_missing"));
}

#[test]
fn a_version_in_the_cv_shows_the_language() {
    let cv = from_text("Ana Ruiz\nSkills\nC++17, C#10 and C").unwrap();
    let found = review(&cv, Some("Requirements\n- C++\n- C#\n- C\n"));
    assert_eq!((found.missing, found.matched.len()), (vec![], 3));
}

/// Written by `XeLaTeX`, which leaves the file to xdvipdfmx. It splits words and raises endings.
#[test]
fn a_file_from_xelatex_keeps_its_words() {
    let text = load(&fixtures("files").join("driver-xelatex.pdf")).text;
    for part in [
        "Transported refrigerated pharmaceuticals throughout Northamptonshire, Nottinghamshire and Gloucestershire, demonstrating extraordinary professionalism, documenting temperature measurements and communicating responsibly with warehouse administrators, pharmacists and veterinary practitioners.",
        "Won the 1st prize for safe driving on the 18th of May 2021, and came 2nd in 2022\u{b9}. Drove 10\u{2075} km",
        "ana@example.com | 07700 900142\n\nExperience\nDriver, Example Haulage, March 2019 to May 2023\n",
    ] {
        assert!(text.contains(part), "{part}\n\n{text}");
    }
}

/// Written by a browser, with Hebrew, Arabic, Latin names, and numbers in the lines.
#[test]
fn a_file_written_from_the_right_is_read_from_the_right() {
    let text = load(&fixtures("files").join("engineer-right-to-left.pdf")).text;
    assert_eq!(
        text,
        "רחל כהן\nrachel@example.com | 050-123-4567\n\nניסיון\nמהנדסת תוכנה, חברת דוגמה 2019 - 2023\n- עבדתי עם Microsoft Excel ועם Python 3 (ארבע שנים)\n- ניהלתי צוות של 12 עובדים בתל אביב, תכננתי את העבודה של כל שבוע, הכנתי דוחות להנהלה ולמדתי עובדים חדשים להשתמש במערכת\n\nخبرة\nفاطمة حسن، مهندسة برمجيات في القاهرة منذ 2019"
    );
}

/// A side column, as many CV designs have, drawn by a browser.
#[test]
fn columns_are_read_one_after_the_other() {
    let cv = load(&fixtures("files").join("cook-two-columns.pdf"));
    let at = |text: &str| cv.text.find(text).unwrap_or_else(|| panic!("{text}"));
    assert!(at("Ana Ruiz") < at("Menu planning") && at("Menu planning") < at("English, fluent"));
    assert!(at("English, fluent") < at("Experience") && at("Experience") < at("Led a kitchen"));
    let review = review(&cv, None);
    let costly: Vec<&str> = review
        .findings
        .iter()
        .filter(|finding| finding.points > 0)
        .map(|finding| finding.code.as_str())
        .collect();
    assert_eq!(costly, ["columns"]);
}

#[test]
fn a_bad_cv_scores_badly_and_says_why() {
    let bad = load(&fixtures("bad").join("many-problems.txt"));
    let review = review(&bad, None);
    assert!(review.score < 60, "{}", review.score);
    for code in [
        "email_unreadable",
        "heading_spelling",
        "weak_openings",
        "birth_date",
        "dates_mixed",
    ] {
        assert!(
            codes(&review).contains(code),
            "{code}: {:?}",
            codes(&review)
        );
    }
    let weak = review
        .findings
        .iter()
        .find(|finding| finding.code == "weak_openings")
        .unwrap();
    assert_eq!(weak.places.len(), 5);
    assert_eq!(weak.places[0].section, "Work Experiance");
    let line = bad
        .text
        .lines()
        .nth(weak.places[0].line as usize - 1)
        .unwrap();
    assert!(line.starts_with(weak.places[0].excerpt.trim_end_matches("...")));
}

#[test]
fn almost_no_text_does_not_earn_points_for_having_no_mistakes() {
    let review = review(&from_text("hello there").unwrap(), None);
    assert!(review.score <= 35, "{}", review.score);
}

/// The nurse's CV with one change.
fn changed(from: &str, to: &str) -> CvText {
    let mut cv = good("nurse");
    assert!(cv.text.contains(from), "{from}");
    cv.text = cv.text.replace(from, to);
    cv
}

fn with_layout(layout: CvLayout) -> CvText {
    CvText {
        layout,
        format: CvFormat::Pdf,
        ..good("nurse")
    }
}

fn with_job_points(points: &str) -> CvText {
    from_text(&format!(
        "Ana Ruiz\nana@example.com\n020 7946 0321\n\nExperience\nCook, Blue Door Cafe, 2019 - 2021\n{points}\n\nEducation\nSouthbank College, 2018\n\nSkills\nCooking, baking, cleaning, ordering, stock, rotas, allergens, and working with others in a small space\n{}",
        "I like calm kitchens and clear plans. ".repeat(8)
    ))
    .unwrap()
}

/// A CV that has the problem, for every check. The review must name it.
fn examples() -> Vec<(&'static str, CvText)> {
    let contact = "Leeds, UK | 07700 900142 | amara.oduya@example.com";
    let words = |count: usize| "calm and steady work every day ".repeat(count / 6);
    vec![
        ("email_missing", changed("amara.oduya@example.com", "")),
        ("email_unreadable", changed("amara.oduya@example.com", "amara.oduya @ example.com")),
        ("phone_missing", changed("07700 900142", "")),
        (
            "contact_in_header",
            CvText {
                layout: CvLayout { header_footer: contact.to_owned(), ..CvLayout::default() },
                ..changed(contact, "Leeds")
            },
        ),
        ("picture_of_text", with_layout(CvLayout { picture_pages: 1, ..CvLayout::default() })),
        ("unreadable_characters", with_layout(CvLayout { unreadable_characters: 40, ..CvLayout::default() })),
        ("columns", with_layout(CvLayout { columns: true, ..CvLayout::default() })),
        ("text_boxes", with_layout(CvLayout { text_boxes: 1, ..CvLayout::default() })),
        ("tables", with_layout(CvLayout { tables: 1, table_characters: 900, ..CvLayout::default() })),
        ("spaced_letters", changed("Education\n", "E D U C A T I O N\n")),
        ("file_format", good("nurse")),
        ("headings_missing", from_text(&format!("Ana Ruiz\nana@example.com\n{}", words(300))).unwrap()),
        (
            "experience_heading_missing",
            from_text("Ana Ruiz\nana@example.com\n\nSkills\nCooking\n\nMy Journey So Far\nCook, Blue Door Cafe, March 2019 - June 2021").unwrap(),
        ),
        ("education_heading_missing", {
            let mut cv = changed("Education\n", "\n");
            cv.text = cv.text.replace("Registration and Training\n", "\n");
            cv
        }),
        ("skills_heading_missing", changed("Skills\n", "\n")),
        ("heading_spelling", changed("Education\n", "Educaton\n")),
        (
            "language_not_checked",
            from_text("Ana Ruiz\nana@example.com\n\nExperiencia\nCocinera en el restaurante de la plaza, con un equipo de cinco para el servicio de la noche y los pedidos del hotel").unwrap(),
        ),
        ("dates_missing", {
            let mut cv = good("nurse");
            cv.text = cv.text.replace("2021", "").replace("2018", "").replace("2015", "");
            cv
        }),
        ("date_unclear", changed("March 2021 - Present", "03/04/2021 - Present")),
        ("dates_backwards", changed("September 2018 - February 2021", "September 2021 - February 2018")),
        ("dates_mixed", changed("September 2018 - February 2021", "09/2018 - 02/2021")),
        ("date_short_year", changed("September 2018 - February 2021", "Sept '18 - Feb '21")),
        ("too_little_text", from_text("Ana Ruiz\nCook").unwrap()),
        (
            "few_results",
            with_job_points("- Cooked lunch\n- Ordered food from suppliers\n- Cleaned the kitchen each day\n- Talked with guests about allergies\n- Wrote the staff rota"),
        ),
        ("long_paragraphs", with_job_points(&words(120))),
        (
            "weak_openings",
            with_job_points("- Responsible for serving 80 guests\n- Duties included ordering for 3 kitchens\n- Cut waste by half"),
        ),
        ("spelling", with_job_points("- Recieved an award for clean kitchens")),
        ("long_points", with_job_points(&format!("- {}", words(66)))),
        (
            "repeated_openings",
            with_job_points("- Cooked 80 lunches a day\n- Cooked for 3 weddings\n- Cooked 20 cakes a week\n- Cooked with 4 others"),
        ),
        ("repeated_word", with_job_points("- Cut waste in the the kitchen by half")),
        ("grammar", with_job_points("- We could of closed, and cut waste by half instead")),
        ("check_words", with_job_points("- Cooked lunch for 80 custoemrs a day")),
        (
            "capitals",
            with_job_points("- Cooked 80 lunches\n- Served 3 weddings\n- cleaned 2 kitchens\n- Ordered for 4 cafes"),
        ),
        (
            "years_option",
            changed("September 2018 - February 2021", "September 2018 - February 2020"),
        ),
        (
            "short",
            from_text(&format!("Ana Ruiz\nana@example.com\n\nExperience\nCook, Blue Door Cafe, 2014 - 2021\n{}", words(84))).unwrap(),
        ),
        ("long", with_job_points(&"- Cooked lunch for 80 guests and planned the week\n".repeat(110))),
        ("id_number", changed("References\n", "National Insurance number: QQ 12 34 56 C\n\nReferences\n")),
        ("birth_date", changed("Leeds, UK", "Date of birth: 4 May 1991")),
        ("marital_status", changed("Leeds, UK", "Marital status: single")),
        ("personal_traits", changed("Leeds, UK", "Gender: female")),
        ("photo", with_layout(CvLayout { portrait: true, ..CvLayout::default() })),
    ]
}

#[test]
fn every_check_finds_its_problem_and_costs_what_it_says() {
    let guide = include_str!("../../../docs/CV_CHECKS.md");
    let in_guide: std::collections::HashMap<&str, u32> = guide
        .lines()
        .filter_map(|line| {
            let mut cells = line.strip_prefix("| `")?.split('|').map(str::trim);
            let code = cells.next()?.trim_end_matches('`');
            Some((code, cells.nth(1)?.parse().ok()?))
        })
        .collect();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (code, cv) in examples() {
        let review = review(&cv, None);
        let finding = review
            .findings
            .iter()
            .find(|finding| finding.code == code)
            .unwrap_or_else(|| panic!("{code} not found: {:?}", codes(&review)));
        let check = checks().iter().find(|check| check.code == code).unwrap();
        assert_eq!(
            (finding.group, finding.severity),
            (check.group, check.severity),
            "{code}"
        );
        // One case costs the whole weight, unless the guide says that more cases cost more.
        let cost = match code {
            "spelling" => 5,
            "grammar" => 3,
            "check_words" => 2,
            _ => check.points,
        };
        assert_eq!(finding.points, cost, "{code}");
        // A group never falls below zero, so the score falls by exactly that much or less.
        let group = review
            .groups
            .iter()
            .find(|group| group.group == check.group)
            .unwrap();
        let taken: u32 = review
            .findings
            .iter()
            .filter(|finding| finding.group == check.group)
            .map(|finding| finding.points)
            .sum();
        assert_eq!(group.earned, group.possible.saturating_sub(taken), "{code}");
        assert_eq!(
            in_guide.get(code),
            Some(&check.points),
            "{code} in the guide"
        );
        seen.insert(code);
    }
    let job = [
        ("job_terms_missing", "You must know Terraform."),
        ("job_text_unclear", "Come and join us!"),
    ];
    for (code, text) in job {
        assert!(
            codes(&review(&good("nurse"), Some(text))).contains(code),
            "{code}"
        );
        seen.insert(code);
    }
    let all: BTreeSet<&str> = checks().iter().map(|check| check.code).collect();
    assert_eq!(seen, all, "every check needs an example");
}

#[test]
fn a_single_change_to_a_good_cv_costs_only_its_own_points() {
    for (code, cv) in examples() {
        // These are built from scratch, or change more than one thing.
        if cv.text.starts_with("Ana Ruiz")
            || ["contact_in_header", "education_heading_missing"].contains(&code)
        {
            continue;
        }
        let review = review(&cv, None);
        let costly: Vec<&str> = review
            .findings
            .iter()
            .filter(|finding| finding.points > 0 && finding.code != code)
            .map(|finding| finding.code.as_str())
            .collect();
        assert!(costly.is_empty(), "{code} also gave {costly:?}");
    }
}

#[test]
fn the_score_is_the_sum_of_its_parts() {
    assert_eq!(
        CvGroup::ALL.iter().map(|group| group.points()).sum::<u32>(),
        100
    );
    for (code, cv) in examples() {
        let review = review(&cv, None);
        assert_eq!(
            review.groups.iter().map(|group| group.earned).sum::<u32>(),
            review.score,
            "{code}"
        );
        let lost: u32 = review.findings.iter().map(|finding| finding.points).sum();
        assert_eq!(100 - lost, review.score, "{code}");
        for finding in &review.findings {
            assert!(
                finding.places.len() <= 5 && !finding.fix.is_empty(),
                "{code}"
            );
        }
    }
}

#[test]
fn messages_are_plain_and_say_what_the_score_is() {
    for (_, cv) in examples() {
        let review = review(&cv, Some("You must have a CSCS card."));
        assert!(review.note.contains("JobHelm's own guide"));
        for finding in &review.findings {
            let text = format!("{} {}", finding.message, finding.fix);
            assert!(!text.contains(['\u{2014}', '\u{2013}', '!']), "{text}");
            assert!(
                finding.message.ends_with('.') && finding.fix.ends_with('.'),
                "{text}"
            );
        }
    }
}

#[test]
fn work_words_are_not_private_details() {
    let cv = with_job_points(
        "- Checked the date of birth of 40 patients a day\n- Helped married couples with children aged 5\n- Age 60 and over: ran 2 lunch clubs",
    );
    let codes_found = review(&cv, None);
    for code in [
        "birth_date",
        "marital_status",
        "personal_traits",
        "id_number",
    ] {
        assert!(!codes(&codes_found).contains(code), "{code}");
    }
}

fn compared(name: &str) -> CvReview {
    let job = std::fs::read_to_string(fixtures("jobs").join(format!("{name}.txt"))).unwrap();
    let plain = review(&good(name), None);
    let with_job = review(&good(name), Some(&job));
    assert_eq!(
        plain.score, with_job.score,
        "a job text must not change the score"
    );
    with_job
}

#[test]
fn each_profession_is_compared_with_its_job() {
    for (name, matched, missing) in [
        (
            "nurse",
            vec![
                "NMC registration",
                "intravenous therapy",
                "Immediate Life Support",
                "Wound care",
            ],
            vec!["Venepuncture", "non-invasive ventilation"],
        ),
        (
            "teacher",
            vec!["Qualified Teacher Status", "Key Stage 2", "SEND"],
            vec!["enhanced DBS check"],
        ),
        (
            "electrician",
            vec![
                "18th Edition",
                "2391",
                "ECS",
                "Full driving licence",
                "EICR",
            ],
            vec!["PAT testing", "IPAF"],
        ),
        (
            "graduate",
            vec!["Bachelor's degree", "PCR", "Excel", "R"],
            vec!["Cell culture", "GLP"],
        ),
        (
            "engineer",
            vec!["Go", "PostgreSQL", "Kafka", "CI/CD"],
            vec!["Docker", "GraphQL"],
        ),
    ] {
        let found = compared(name);
        for term in matched {
            assert!(
                found.matched.iter().any(|other| other == term),
                "{name}: {term} in {:?}",
                found.matched
            );
        }
        for term in missing {
            let mut listed = found.missing.iter().chain(&found.possible);
            assert!(
                listed.any(|other| other == term),
                "{name}: {term} in {:?} and {:?}",
                found.missing,
                found.possible
            );
        }
        // Benefits and alternatives are not asked of the person.
        for term in [
            "counselling",
            "childcare",
            "Java",
            "Rust",
            "MySQL",
            "CSCS",
            "chemistry",
            "401k",
        ] {
            assert!(
                !found.missing.iter().any(|other| other == term),
                "{name}: {term}"
            );
        }
    }
    let nurse = compared("nurse");
    let importance = |term: &str| {
        let keywords = &nurse.job.as_ref().unwrap().keywords;
        keywords
            .iter()
            .find(|keyword| keyword.term == term)
            .unwrap()
            .importance
    };
    assert_eq!(importance("Wound care"), CvImportance::Required);
    assert_eq!(importance("Venepuncture"), CvImportance::Preferred);
}

#[test]
fn the_guide_lists_every_check_with_its_weight() {
    let guide = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/CV_CHECKS.md");
    let guide = std::fs::read_to_string(guide).unwrap();
    for group in CvGroup::ALL {
        let row = format!("| {} | {} |", group.label(), group.points());
        assert!(guide.contains(&row), "docs/CV_CHECKS.md needs: {row}");
    }
    for check in checks() {
        let severity = format!("{:?}", check.severity).to_lowercase();
        let evidence = format!("{:?}", check.evidence).to_lowercase();
        let row = format!(
            "| `{}` | {severity} | {} | {evidence} | {} |",
            check.code, check.points, check.about
        );
        assert!(guide.contains(&row), "docs/CV_CHECKS.md needs: {row}");
    }
}

#[test]
fn private_text_stays_out_of_debug_output() {
    let cv = good("nurse");
    let review = review(&cv, None);
    let shown = format!("{cv:?} {review:?}");
    assert!(
        !shown.contains("Amara") && !shown.contains("07700"),
        "{shown}"
    );
}

#[test]
fn a_saved_cv_loads_again() {
    let cv = good("nurse");
    let saved = serde_json::to_string(&cv).unwrap();
    assert_eq!(serde_json::from_str::<CvText>(&saved).unwrap(), cv);
    let old = r#"{"file_name":"a.txt","format":"text","text":"Ana"}"#;
    assert_eq!(
        serde_json::from_str::<CvText>(old).unwrap().layout,
        CvLayout::default()
    );
}

/// The command line reads these names from the JSON.
#[test]
fn the_json_has_the_names_the_app_prints() {
    let bad = load(&fixtures("bad").join("many-problems.txt"));
    let json = serde_json::to_value(review(
        &bad,
        Some("You must have a CSCS card and know Excel."),
    ))
    .unwrap();
    assert!(json["score"].is_u64());
    assert_eq!(json["matched"], serde_json::json!([]));
    assert_eq!(json["missing"], serde_json::json!(["CSCS card", "Excel"]));
    let findings = json["findings"].as_array().unwrap();
    for finding in findings {
        for name in ["message", "fix", "where"] {
            assert!(finding[name].is_string(), "{name}");
        }
    }
    let weak = findings
        .iter()
        .find(|finding| finding["code"] == "weak_openings")
        .unwrap();
    assert_eq!(
        weak["where"],
        "Line 7 in Work Experiance: - Responsible for the shop floor, and 4 more places"
    );
    let without = serde_json::to_value(review(&bad, None)).unwrap();
    assert_eq!(
        (&without["matched"], &without["job"]),
        (&serde_json::json!([]), &serde_json::Value::Null)
    );
}

/// The longest text accepted, in shapes that could make a check slow.
#[test]
fn the_longest_texts_are_checked_quickly() {
    let started = std::time::Instant::now();
    for unit in [
        "a ",
        "\n",
        "- Led a team of 4\n",
        "1",
        "@",
        "2019 - ",
        "a@",
        "(",
        "word",
    ] {
        let text = unit.repeat(MAX_TEXT_CHARS / unit.len());
        if let Ok(cv) = from_text(&text) {
            let _ = review(&cv, Some(&text));
        }
    }
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
}

/// People write how long a job lasted, with or without dates. In a large trial that did better.
/// A job text comes from strangers. Some of these took many seconds even in a release build, when
/// the time grew with the square of the length. Now each takes well under a second in a debug
/// build on a laptop, so the limit leaves room for a slow machine.
#[test]
fn a_text_that_repeats_itself_does_not_hang() {
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(15);
    let cook =
        from_text("Ana Ruiz\nCook since 2019. Python, C++ and a degree in biology.").unwrap();
    for piece in [
        "degree in ",
        "degree in biology, ",
        "bachelor's ",
        "electrical, mechanical engineering ",
        "must have ",
        "experience performing ",
        "experience with crop, ",
        "Requirements: ",
        "strong audit and ",
        "Python or Java. Rust or Ruby. ",
        "C++ ",
        "C ",
        "R. ",
        "Excel and ",
        "x; ",
        "- Python\n",
        "C 2019 - 2021 ",
        "calender ",
        "20 \u{b0}C ",
        "French ",
        "Ruby Patel | ",
    ] {
        let text: String = piece.chars().cycle().take(60_000).collect();
        for (cv, job) in [
            (cook.clone(), Some(text.as_str())),
            (from_text(&text).unwrap(), None),
            (
                from_text(&text).unwrap(),
                Some("Requirements\n- Fluent French, MIG welding, SQL and a degree\n"),
            ),
        ] {
            let start = std::time::Instant::now();
            let _ = review(&cv, job);
            let time = start.elapsed();
            assert!(
                time < LIMIT,
                "{piece:?} as a job text, {}: {time:?}",
                job.is_some()
            );
        }
    }
}

#[test]
fn how_long_a_job_lasted_is_as_good_as_its_dates() {
    let mut cv = good("nurse");
    for (dates, years) in [
        ("March 2021 - Present", "5 years"),
        ("September 2018 - February 2021", "(2 years 6 months)"),
        ("September 2015 - July 2018", "three years"),
    ] {
        assert!(cv.text.contains(dates));
        cv.text = cv.text.replace(dates, years);
    }
    let with_years = review(&cv, None);
    assert_eq!(with_years.score, 100, "{:#?}", with_years.findings);
    // Without either, the reader is left guessing.
    cv.text = cv
        .text
        .replace("5 years", "")
        .replace("(2 years 6 months)", "")
        .replace("three years", "")
        .replace("2024", "")
        .replace("2023", "");
    assert!(codes(&review(&cv, None)).contains("dates_missing"));
}

#[test]
fn a_gap_is_met_with_an_option_and_costs_nothing() {
    let gap = changed(
        "September 2018 - February 2021",
        "September 2018 - February 2020",
    );
    let review_of_gap = review(&gap, None);
    assert_eq!(review_of_gap.score, 100);
    let option = review_of_gap
        .findings
        .iter()
        .find(|finding| finding.code == "years_option")
        .unwrap();
    assert!(
        option.message.contains("Many people have that"),
        "{}",
        option.message
    );
    assert_eq!(option.points, 0);

    // Time that is accounted for, or under a year, is not remarked on.
    for (from, to) in [
        (
            "September 2018 - February 2021",
            "September 2018 - June 2020",
        ),
        (
            "September 2018 - February 2021",
            "September 2018 - February 2020\nCareer break to care for my father, February 2020 - March 2021",
        ),
    ] {
        assert!(
            !codes(&review(&changed(from, to), None)).contains("years_option"),
            "{to}"
        );
    }
}

/// Who someone is, and where they come from, must not change what JobHelm says.
#[test]
fn names_places_and_breaks_do_not_change_the_score() {
    for name in GOOD.map(|(name, _)| name) {
        let cv = good(name);
        let first_line = cv.text.lines().next().unwrap().to_owned();
        let before = review(&cv, None);
        for person in [
            "Emily Walsh",
            "Lakisha Washington",
            "Jamal Robinson",
            "Mohammed Al-Farsi",
            "Nguyễn Thị Minh Khai",
            "Siobhán Ní Bhriain",
            "Oluwaseun Adébáyò",
            "Priya Subramaniam",
            "José de la Cruz Hernández",
            "Søren Kjærgaard",
            "Xiǎomíng Wáng",
            "王小明",
            "Анна Иванова",
            "محمد علي",
            "Fareed Waheed",
            "Jhon Smyth",
            "Micheal Manger",
            "Grace Married",
            "bell hooks",
            "O'Brien-Nkosi",
        ] {
            let mut other = cv.clone();
            other.text = other.text.replacen(&first_line, person, 1);
            let after = review(&other, None);
            assert_eq!(
                (after.score, codes(&after)),
                (before.score, codes(&before)),
                "{name}: {person}"
            );
        }
    }
}

#[test]
fn the_country_of_education_does_not_change_the_score() {
    for (name, school) in [
        ("nurse", "University of Wharfedale"),
        ("graduate", "Brazos State University"),
        ("engineer", "Lakeshore University"),
    ] {
        let cv = good(name);
        let before = review(&cv, None);
        for other_school in [
            "University of Lagos, Nigeria",
            "Universidad Nacional de Colombia, Bogotá",
            "Université de Kinshasa, République démocratique du Congo",
            "Uniwersytet Jagielloński, Kraków",
            "Tribhuvan University, Kathmandu, Nepal",
            "Technische Universität München",
            "Đại học Quốc gia Hà Nội",
            "Kabul Polytechnic University",
            "北京大学",
        ] {
            let mut other = cv.clone();
            assert!(other.text.contains(school));
            other.text = other.text.replace(school, other_school);
            let after = review(&other, None);
            assert_eq!(
                (after.score, codes(&after)),
                (before.score, codes(&before)),
                "{name}: {other_school}"
            );
        }
    }
}

#[test]
fn an_explained_break_does_not_change_the_score() {
    for explained in [
        "Career break to care for my mother\nMarch 2019 - February 2021",
        "Maternity leave, March 2019 - February 2021",
        "Time out to recover from an illness, now fully recovered (2 years)",
        "Looked for work after redundancy, 2019 - 2021",
        "Moved to the UK as a refugee and learned English, March 2019 - February 2021",
    ] {
        let cv = changed(
            "September 2018 - February 2021",
            &format!("September 2017 - February 2019\n\n{explained}"),
        );
        let review = review(&cv, None);
        assert_eq!(review.score, 100, "{explained}: {:#?}", review.findings);
    }
}

#[test]
fn clean_writing_counts_for_more_than_any_other_part() {
    let most = CvGroup::ALL
        .into_iter()
        .max_by_key(|group| group.points())
        .unwrap();
    assert_eq!(most, CvGroup::Writing);
    let score = |points: &str| review(&with_job_points(points), None).score;
    let clean = score("- Received an award for clean kitchens\n- Managed orders for 3 sites");
    let one = score("- Recieved an award for clean kitchens\n- Managed orders for 3 sites");
    let two = score("- Recieved an award for clean kitchens\n- Managment of orders for 3 sites");
    assert_eq!((clean - one, one - two), (5, 3));
}

#[test]
fn unsure_words_are_asked_about_and_sure_ones_are_not() {
    let review = review(&with_job_points("- Recieved 80 custoemrs a day"), None);
    let message = |code: &str| {
        &review
            .findings
            .iter()
            .find(|finding| finding.code == code)
            .unwrap()
            .message
    };
    assert_eq!(
        message("spelling"),
        "Spelling: \"Recieved\" should be \"received\"."
    );
    assert_eq!(
        message("check_words"),
        "Check this word: \"custoemrs\" (did you mean \"customers\"?)."
    );
}

#[test]
fn coverage_is_shown_without_a_push_to_reach_all() {
    let review = compared("nurse");
    let job = review.job.as_ref().unwrap();
    // Only clear terms count.
    let clear: Vec<_> = job
        .keywords
        .iter()
        .filter(|keyword| keyword.confidence == CvConfidence::Clear)
        .collect();
    let shown = clear.iter().filter(|keyword| keyword.in_cv).count();
    assert_eq!(job.coverage, u32::try_from(shown * 100 / clear.len()).ok());
    assert!(job.advice.contains("A third to a half is common"));
    assert!(
        job.advice
            .contains("If one does not apply to you, leave it out")
    );
    assert!(!codes(&review).contains("job_terms_missing"));
}

#[test]
fn missing_terms_start_with_what_the_job_stresses() {
    let job = "About the role\nYou will use Tableau. Tableau reports go to the board, and Tableau is our main tool.\nRequirements\n- Python\n- SQL. We use SQL all day, and test SQL.\nNice to have\n- Kafka";
    let review = review(&from_text("Ana Ruiz\nCook").unwrap(), Some(job));
    assert_eq!(review.missing, ["SQL", "Python", "Tableau", "Kafka"]);
    let keywords = &review.job.unwrap().keywords;
    assert_eq!(
        keywords
            .iter()
            .map(|keyword| keyword.mentions)
            .collect::<Vec<_>>(),
        [3, 1, 3, 1]
    );
}

#[test]
fn length_advice_starts_where_the_guide_says() {
    let with_words = |count: usize, years: &str| {
        let start = format!("Ana Ruiz\n\nExperience\nCook ({years})\n");
        let have = start
            .split_whitespace()
            .filter(|word| word.contains(char::is_alphanumeric))
            .count();
        from_text(&format!("{start}{}", "cook ".repeat(count - have))).unwrap()
    };
    let is_long = |cv: &CvText| codes(&review(cv, None)).contains("long");
    assert!(!is_long(&with_words(900, "4 years")) && is_long(&with_words(901, "4 years")));
    assert!(!is_long(&with_words(1_400, "5 years")) && is_long(&with_words(1_401, "5 years")));
    assert!(!is_long(&with_words(1_900, "15 years")) && is_long(&with_words(1_901, "15 years")));
    let pages = |count: u32| {
        let layout = CvLayout {
            pages: Some(count),
            ..CvLayout::default()
        };
        CvText {
            layout,
            ..with_words(300, "4 years")
        }
    };
    assert!(!is_long(&pages(2)) && is_long(&pages(3)));
    // The message names what is long.
    let message = |cv: &CvText| {
        let review = review(cv, None);
        let long = review
            .findings
            .into_iter()
            .find(|finding| finding.code == "long");
        long.unwrap().message
    };
    assert!(message(&pages(3)).contains("has 3 pages"));
    assert!(message(&with_words(901, "4 years")).contains("about 901 words"));
}

#[test]
fn a_few_small_letters_are_noticed_and_a_habit_is_not() {
    let noticed = |starts: &[&str]| {
        let points: Vec<String> = starts
            .iter()
            .map(|start| format!("- {start} 80 lunches a day"))
            .collect();
        let points = points.join("\n");
        let review = review(&with_job_points(&points), None);
        codes(&review).contains("capitals")
    };
    assert!(noticed(&["Cooked", "Served", "Packed", "cleaned"]));
    assert!(noticed(&[
        "Cooked", "Served", "Packed", "Sold", "cleaned", "made"
    ]));
    for usual in [
        &["Cooked", "Served", "cleaned"][..],
        &["Cooked", "Served", "Packed", "cleaned", "made"],
        &["Cooked", "Served", "Packed", "dbt"],
        &["Cooked", "Served", "Packed", "iPad"],
        &["Cooked", "Served", "Packed", "to"],
        &["Cooked", "Served", "Packed", "Sold"],
    ] {
        assert!(!noticed(usual), "{usual:?}");
    }
}

#[test]
fn only_a_very_low_share_of_the_job_brings_a_finding() {
    let job = "Requirements\n- Python\n- Docker\n- Kafka\n- Tableau\n- Terraform";
    let finds = |cv: &str, job: &str| {
        codes(&review(&from_text(cv).unwrap(), Some(job))).contains("job_terms_missing")
    };
    assert!(!finds("Ana Ruiz\nPython", job));
    assert!(finds("Ana Ruiz\nPython", &format!("{job}\n- Ansible")));
}

#[test]
fn present_is_the_year_the_caller_gives() {
    let words = "cared for patients ".repeat(330);
    let cv = from_text(&format!(
        "Ana Ruiz\nana@example.org\n\nExperience\nNurse, Maplewood Care\n2024 - present\n{words}"
    ))
    .unwrap();
    let is_long = |year| codes(&jobhelm_cv::review(&cv, None, year, &[])).contains("long");
    // About 1,000 words are many for one year of work, and usual for seven.
    assert!(is_long(2024) && !is_long(2030));
}

/// "It is right", said about a word JobHelm was not sure of.
#[test]
fn an_accepted_word_is_silent_and_free_and_nothing_else_changes() {
    let cv = with_job_points(
        "- Recieved 80 custoemrs a day\n- Cleaned the kitchin for custoemrship talks\n- We could of closed",
    );
    let with = |accepted: &[&str]| {
        let accepted: Vec<String> = accepted.iter().map(|&word| word.to_owned()).collect();
        jobhelm_cv::review(&cv, None, THIS_YEAR, &accepted)
    };
    let asked = |review: &CvReview| -> Vec<String> {
        let finding = review
            .findings
            .iter()
            .find(|finding| finding.code == "check_words");
        finding.map_or_default(|finding| finding.words.clone())
    };
    let others = |review: &CvReview| -> Vec<jobhelm_cv::CvFinding> {
        let findings = review.findings.iter();
        findings
            .filter(|finding| finding.code != "check_words")
            .cloned()
            .collect()
    };

    let before = with(&[]);
    assert_eq!(before, review(&cv, None));
    assert_eq!(asked(&before), ["custoemrs", "kitchin"]);

    for spelling in ["kitchin", "KITCHIN", "Kitch\u{ed}n", " kitchin "] {
        let after = with(&[spelling]);
        assert_eq!(asked(&after), ["custoemrs"], "{spelling}");
        assert_eq!(after.score, before.score + 2, "{spelling}");
        assert_eq!(others(&after), others(&before), "{spelling}");
    }
    let all = with(&["kitchin", "custoemrs"]);
    assert_eq!((asked(&all).len(), all.score), (0, before.score + 4));
    assert!(!codes(&all).contains("check_words"));

    // Only whole words count.
    for part in [
        "kitch",
        "kitchins",
        "custoemr",
        "the kitchin",
        "",
        "received",
    ] {
        assert_eq!(with(&[part]), before, "{part}");
    }
}

/// Some misspellings are somebody's name, and a person's word about their own CV is final.
#[test]
fn a_person_can_overrule_a_certain_typo() {
    let cv = with_job_points("- Recieved 80 guests a day\n- Did the managment of orders");
    let with = |accepted: &[String]| jobhelm_cv::review(&cv, None, THIS_YEAR, accepted);
    let words = |review: &CvReview| -> Vec<String> {
        let finding = review
            .findings
            .iter()
            .find(|finding| finding.code == "spelling");
        finding.map_or_default(|finding| finding.words.clone())
    };
    let before = with(&[]);
    assert_eq!(words(&before), ["Recieved", "managment"]);
    let one = with(&["RECIEVED".to_owned()]);
    assert_eq!(
        (words(&one), one.score),
        (vec!["managment".to_owned()], before.score + 3)
    );
    let both = with(&["recieved".to_owned(), "managment".to_owned()]);
    assert!(!codes(&both).contains("spelling"));
    assert_eq!(both.score, before.score + 8);
}

#[test]
fn only_spelling_findings_name_words() {
    for (code, cv) in examples() {
        for finding in review(&cv, None).findings {
            let has_words = ["spelling", "check_words"].contains(&finding.code.as_str());
            assert_eq!(!finding.words.is_empty(), has_words, "{code}");
        }
    }
}

/// Each posting, with its clear and its possible terms.
const POSTINGS: &[(&str, &[&str], &[&str])] = &[
    (
        "accountant",
        &[
            "Bachelor's degree",
            "accounting",
            "finance",
            "CPA",
            "ACCA",
            "GAAP",
            "month-end close",
            "Advanced Excel",
            "NetSuite",
        ],
        &[],
    ),
    (
        "carpenter",
        &["CSCS card", "carpentry", "reading drawings"],
        &[],
    ),
    (
        "chef",
        &[
            "food hygiene certificate",
            "fine dining",
            "stock control",
            "HACCP",
        ],
        &[],
    ),
    (
        "driver",
        &["HGV Class 2", "driver CPC", "Forklift licence"],
        &[],
    ),
    (
        "electrician",
        &[
            "NVQ",
            "18th Edition",
            "Full driving licence",
            "power tools",
            "EICR",
            "fault finding",
        ],
        &[],
    ),
    (
        "engineer",
        &[
            "Python",
            "Go",
            "Rust",
            "PostgreSQL",
            "Kafka",
            "Kubernetes",
            "Terraform",
        ],
        &[],
    ),
    (
        "lawyer",
        &[
            "Juris Doctor",
            "licence to practise law",
            "litigation",
            "contract drafting",
        ],
        &[],
    ),
    (
        "nurse",
        &[
            "Registered nurse",
            "NMC pin",
            "wound care",
            "IV therapy",
            "electronic patient records",
            "Immediate Life Support",
        ],
        &[],
    ),
    (
        "scientist",
        &[
            "BSc",
            "biology",
            "chemistry",
            "flow cytometry",
            "R",
            "PCR",
            "cell culture",
        ],
        &[],
    ),
    ("shop", &["customer service", "cash handling"], &["retail"]),
    (
        "teacher",
        &[
            "Qualified Teacher Status",
            "phonics",
            "behaviour management",
            "Key Stage 2",
            "SEN",
            "Spanish",
        ],
        &[],
    ),
    (
        "welder",
        &[
            "MIG",
            "TIG welding",
            "read blueprints",
            "OSHA 10",
            "OSHA 30",
        ],
        &["aluminium fabrication"],
    ),
];

/// Short invented postings with the kinds of noise that real ones have: time zones, places,
/// benefits, slogans, the employer's own products, other teams, and the law.
#[test]
fn postings_from_many_professions_give_only_what_they_ask_for() {
    for (name, clear, possible) in POSTINGS {
        let job =
            std::fs::read_to_string(fixtures("postings").join(format!("{name}.txt"))).unwrap();
        let review = review(&from_text("Ana Ruiz\nzzzz").unwrap(), Some(&job));
        assert_eq!(review.missing, *clear, "{name}");
        assert_eq!(review.possible, *possible, "{name}");
    }
}

/// The reason given has to be the one that applies.
#[test]
fn many_pages_with_few_words_are_called_many_pages() {
    let text = format!(
        "Ana Ruiz\n\nExperience\nCook, Blue Door Cafe (3 years)\n{}",
        "cook ".repeat(690)
    );
    let mut cv = from_text(&text).unwrap();
    cv.layout.pages = Some(5);
    let review = review(&cv, None);
    let long = review
        .findings
        .iter()
        .find(|finding| finding.code == "long")
        .unwrap();
    assert!(
        long.message.contains("5 pages") && !long.message.contains("words"),
        "{}",
        long.message
    );
    assert_eq!(long.points, 0);
}

/// Each of these once cost points, or came with advice to delete something true.
#[test]
fn true_lines_of_a_cv_are_not_mistaken_for_something_else() {
    for job in [
        "HM Passport Office, 2018 - 2021",
        "Passport Officer, Home Office, 2015 - 2018",
        "Caseworker, Department of Education\nDepartment of Education\nMarch 2018 - May 2021",
        "Department of Education\nMarch 2018 - May 2021",
        "Head of Training\nMarch 2018 - May 2021",
        "Pearson Education\nMarch 2018 - May 2021",
        "Developer, Acme, March 2018 - May 2021\nTechnologies: Go, Kafka\nTester, Beta, March 2012 - February 2018",
    ] {
        let cv = changed(
            "September 2018 - February 2021",
            &format!("September 2018 - February 2021\n\n{job}"),
        );
        let review = review(&cv, None);
        assert_eq!(review.score, 100, "{job}: {:#?}", review.findings);
    }
    // Two-digit years are a small slip, and not missing dates.
    for dates in ["Jan 21 - Mar 22", "Sep-18 - Feb-21"] {
        let cv = from_text(&format!(
            "Ana Ruiz\nExperience\nNurse, Ward 4, {dates}\n{}",
            "cared for people ".repeat(20)
        ))
        .unwrap();
        let review = review(&cv, None);
        assert!(
            codes(&review).contains("date_short_year") && !codes(&review).contains("dates_missing"),
            "{dates}"
        );
    }
    let no_phone = changed("07700 900142", "01.2021 - 12.2024");
    assert!(codes(&review(&no_phone, None)).contains("phone_missing"));
    let norwegian = changed("07700 900142", "22 33 44 55");
    assert!(!codes(&review(&norwegian, None)).contains("phone_missing"));
    let nanny = changed(
        "Registered nurse with six years",
        "Nanny for children up to 10 years old. Six years",
    );
    assert!(!codes(&review(&nanny, None)).contains("birth_date"));
}

/// Examples from reviews of this program, each once read as a fault in a correct CV.
#[test]
fn correct_lines_cost_nothing() {
    const PHONE: &str = "07700 900142";
    let cv = |phone: &str, top: &str, points: &str| {
        from_text(&format!(
            "Ana Ruiz\nana@example.com | {phone}\n{top}\n\nExperience\nCook, March 2019 till date\n- Cooked lunch for 80 guests and planned the menus with the head chef every week of the year\n- Led four cooks\n{points}\n\nEducation\nSchool, 2018\n\nSkills\nCooking, baking, menus, stock, budgets, rotas, hygiene and training new staff in the kitchen and bar\n"
        ))
        .unwrap()
    };
    let score = |cv: &CvText| {
        let review = review(cv, None);
        let costly: Vec<String> = review
            .findings
            .iter()
            .filter(|finding| finding.points > 0)
            .map(|finding| finding.code.clone())
            .collect();
        (review.score, costly)
    };
    let perfect = (100, Vec::new());
    assert_eq!(score(&cv(PHONE, "", "")), perfect);
    for phone in ["9123 4567", "0171/1234567"] {
        assert_eq!(score(&cv(phone, "", "")), perfect, "{phone}");
    }
    assert!(
        codes(&review(&cv("01.2021 - 12.2024", "", ""), None)).contains("phone_missing"),
        "a date is no phone number"
    );
    for top in [
        "Nanny for children up to 12 years old",
        "Engineer @ Stripe",
        "Calender operator",
    ] {
        assert_eq!(score(&cv(PHONE, top, "")), perfect, "{top}");
    }
    for points in [
        "- Worked one-to-one with pupils\n- Worked one-to-one with 3 cooks",
        "- Art (A A B)",
        "- Calender operator for 2 years",
    ] {
        assert_eq!(score(&cv(PHONE, "", points)), perfect, "{points}");
    }
    // Without an address, a job "@" a company is not called a broken one.
    let text = cv(PHONE, "Engineer @ Stripe", "")
        .text
        .replace("ana@example.com", "Leeds");
    assert!(codes(&review(&from_text(&text).unwrap(), None)).contains("email_missing"));
}

#[test]
fn headings_with_an_icon_are_headings() {
    let plain = good("nurse");
    for icon in ["\u{25a0}", "\u{27a4}", "\u{f0b7}"] {
        let mut text = plain.text.clone();
        for heading in ["Clinical Experience", "Education", "Skills"] {
            let shown = heading.rsplit(' ').next().unwrap().to_uppercase();
            text = text.replace(&format!("\n{heading}\n"), &format!("\n{icon} {shown}\n"));
        }
        let review = review(&from_text(&text).unwrap(), None);
        assert_eq!(review.score, 100, "{icon}: {:?}", codes(&review));
    }
}
