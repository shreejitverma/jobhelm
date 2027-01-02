//! How senior a role is, when its title alone leaves no doubt.
//!
//! A wrong level hides a job from everyone who asks for the right one, while a job
//! without a level is offered to all. So only a few plain forms count, and every
//! other title says nothing: a "Manager" can lead fifty people or none.

use jobhelm_core::Level;

use crate::fold::fold;

/// Words for people who teach or look after learners. With one of them, "internship" is what
/// the job is about.
const RUNS_PROGRAMMES: &[&str] = &[
    "administrator",
    "adviser",
    "advisor",
    "assessor",
    "assistant",
    "chair",
    "coordinator",
    "counselor",
    "counsellor",
    "dean",
    "director",
    "faculty",
    "head",
    "instructor",
    "lead",
    "leader",
    "lecturer",
    "manager",
    "mentor",
    "officer",
    "physician",
    "professor",
    "recruiter",
    "specialist",
    "supervisor",
    "teacher",
    "trainer",
    "tutor",
];

/// A "Senior Director" has two levels in one title, so it has none.
const HIGH: &[&str] = &["chief", "director", "head", "president"];

/// Words of someone who helps a person with a high title.
const HELPERS: &[&str] = &["aide", "assistant", "ea", "pa", "secretary"];

/// What follows "junior" or "senior" when it is about a school or about age.
const NOT_RANKS: &[&str] = &[
    "achievement",
    "care",
    "center",
    "centre",
    "citizen",
    "citizens",
    "college",
    "community",
    "companion",
    "high",
    "home",
    "homes",
    "housing",
    "kindergarten",
    "league",
    "living",
    "school",
    "schools",
    "services",
    "varsity",
    "year",
];

/// Names of jobs without one of the endings in [`is_job`].
const JOBS: &[&str] = &[
    "agent",
    "associate",
    "attorney",
    "chef",
    "clerk",
    "cook",
    "counsel",
    "executive",
    "nurse",
    "paralegal",
    "representative",
];

/// The version of [`level_of`]. Raise it with every change to what it answers,
/// so that stored jobs are looked at again.
pub const LEVEL_RULE: u32 = 8;

/// Judges a role's level from its title, or `None` when the title does not say so
/// in one of these forms:
///
/// - an intern or internship, an apprentice or apprenticeship, a trainee, or a
///   graduate programme, unless the job is to run one. A programme does not count
///   either when another part of the title names a job;
/// - "junior" at the start, and "senior" at the start before a job;
/// - "head of", "director of", "vice president", and "chief ... officer" at the start.
///
/// A title that names two levels, such as "Junior/Senior Accountant", says neither.
#[must_use]
pub fn level_of(title: &str) -> Option<Level> {
    let parts = parts(title);
    let has = |words: &[&str]| {
        let mut all = parts.iter().flatten();
        all.any(|word| words.contains(&word.as_str()))
    };
    let runs_programmes = has(RUNS_PROGRAMMES);
    let helps = has(HELPERS);
    let mut found: Option<Level> = None;
    for (at, part) in parts.iter().enumerate() {
        let words: Vec<&str> = part.iter().map(String::as_str).collect();
        let others = parts.iter().enumerate().filter(|(other, _)| *other != at);
        let is_named = others.flat_map(|(_, part)| part).any(|word| is_job(word));
        // "Administrative Coordinator, Director of Nursing" works for one.
        let helps = helps || parts[..at].iter().flatten().any(|word| is_job(word));
        let Some(level) =
            learner(&words, runs_programmes, is_named).or_else(|| rank(&words, helps))
        else {
            continue;
        };
        if found.is_some_and(|other| other != level) {
            return None;
        }
        found = Some(level);
    }
    let (low, high) = (has(&["junior", "jr", "entry"]), has(&["senior", "sr"]));
    let has_two = low && high || has(&["mid"]) && (low || high);
    found.filter(|_| !has_two)
}

/// The words of each part of a title, folded. A comma, bracket, dash, or slash ends a part.
fn parts(title: &str) -> Vec<Vec<String>> {
    title
        .replace(['\'', '\u{2019}', '.'], "")
        .replace(" - ", "|")
        .split([
            ',', ';', ':', '(', ')', '[', ']', '/', '|', '\u{2013}', '\u{2014}',
        ])
        .map(|part| {
            let words = part.split(|c: char| !c.is_alphanumeric());
            words.filter(|word| !word.is_empty()).map(fold).collect()
        })
        .collect()
}

/// The level of someone who learns the job.
fn learner(words: &[&str], runs_programmes: bool, is_named: bool) -> Option<Level> {
    let is_year = |word: &&str| word.bytes().all(|byte| byte.is_ascii_digit());
    let end = words.iter().rposition(|word| !is_year(word))? + 1;
    let (words, is_programme) = match &words[..end] {
        [words @ .., "program" | "programme" | "scheme"] => (words, true),
        words => (words, false),
    };
    let last = *words.last()?;
    let of_a_person = |word: &str| match word {
        "intern" => Some(Level::Intern),
        "apprentice" | "trainee" => Some(Level::Entry),
        _ => None,
    };
    if !is_programme && let Some(level) = of_a_person(last) {
        return Some(level);
    }
    if runs_programmes || is_programme && is_named {
        return None;
    }
    let learns = words.iter().enumerate().find_map(|(at, word)| {
        // "Apprenticeship Skills Coach" is about other people.
        let is_held = at + 1 == words.len() || at > 0 && is_job(words[at - 1]);
        match *word {
            "intern" => Some(Level::Intern),
            "apprentice" => Some(Level::Entry),
            "internship" if is_held => Some(Level::Intern),
            "apprenticeship" if is_held => Some(Level::Entry),
            _ => None,
        }
    });
    match last {
        "graduate" if is_programme => Some(Level::Entry),
        _ => learns
            .or_else(|| of_a_person(last))
            .or_else(|| of_a_person(words[0])),
    }
}

/// The level of someone who has the job, by the words that open a part of the title.
fn rank(words: &[&str], helps: bool) -> Option<Level> {
    match words {
        ["junior" | "jr" | "senior" | "sr", rest @ ..]
            if rest.iter().any(|word| HIGH.contains(word)) =>
        {
            None
        }
        ["junior" | "jr", rest @ ..] => {
            let is_rank = rest.first().is_none_or(|next| !NOT_RANKS.contains(next));
            is_rank.then_some(Level::Entry)
        }
        ["senior" | "sr", next, ..] => {
            let is_rank =
                !NOT_RANKS.contains(next) && words.last().is_some_and(|last| is_job(last));
            is_rank.then_some(Level::Senior)
        }
        _ if helps => None,
        ["head" | "director", "of", _, ..]
        | ["vice", "president", ..]
        | ["chief", _, .., "officer"] => Some(Level::Lead),
        _ => None,
    }
}

/// True for a word that names a job, by how such words end.
fn is_job(word: &str) -> bool {
    const ENDINGS: &[&str] = &[
        "er", "or", "ist", "ian", "ant", "yst", "ect", "man", "woman",
    ];
    let is_no_job = matches!(word, "summer" | "winter" | "center");
    JOBS.contains(&word) || !is_no_job && ENDINGS.iter().any(|ending| word.ends_with(ending))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(clippy::too_many_lines, reason = "one table")]
    fn levels_from_titles() {
        use Level::{Entry, Intern, Lead, Senior};
        let table: &[(&str, Option<Level>)] = &[
            ("Software Engineer Intern", Some(Intern)),
            ("Senior Director, Product", None),
            ("Senior Medical Director", None),
            ("Senior Creative Director", None),
            ("Senior Director of Engineering", None),
            ("Senior Vice President, Sales", None),
            ("Junior Vice President", None),
            ("Software Engineer - Internship", Some(Intern)),
            ("Software Engineer (Internship)", Some(Intern)),
            ("Electrician - Apprenticeship", Some(Entry)),
            ("Plumber (Apprenticeship)", Some(Entry)),
            ("Marketing Internship - September 2027", Some(Intern)),
            ("Engineering Internship - Denver", Some(Intern)),
            ("Summer Intern Engineering", Some(Intern)),
            ("Internship Coordinator", None),
            ("Head of Apprenticeship Delivery", Some(Lead)),
            ("Apprenticeship Skills Coach", None),
            ("Apprenticeship Delivery Consultant", None),
            ("Apprenticeship Engagement Executive", None),
            ("Internship Programme Ambassador", None),
            ("Engineering Internship Partner", None),
            ("Electrician Apprenticeship Level 3", Some(Entry)),
            ("Receptionist, Senior Health Center", None),
            ("Registered Nurse - Senior Wellness Center", None),
            ("Junior/Mid-Level Developer", None),
            ("Administrative Coordinator, Director of Nursing", None),
            ("Executive Business Partner, Chief Product Officer", None),
            ("Dean, Graduate Program", None),
            ("Chair, Graduate Programme", None),
            ("Junior Kindergarten Teacher", None),
            ("Professor, Graduate Program", None),
            ("Professor of Nursing, Graduate Program", None),
            ("Lecturer, Graduate Programme", None),
            ("Adjunct Faculty - Graduate Program", None),
            ("Physician, Internship Program", None),
            ("Psychologist - Doctoral Internship Program", None),
            ("Lecturer Graduate Programme", None),
            ("2027 Summer Internship - Finance", Some(Intern)),
            ("Product Manager Intern", Some(Intern)),
            ("Product Manager Internship (Summer 2027)", None),
            ("Nursing Internship", Some(Intern)),
            ("Working Student - Marketing", None),
            ("Working Student Marketing", None),
            ("Intern, Program Management", Some(Intern)),
            ("Werkstudent (m/w/d) Buchhaltung", None),
            ("Praktikum Personalwesen", None),
            ("Industrial Placement - Chemistry", None),
            ("12-Month Placement, Supply Chain", None),
            ("Summer 2027 Co-op - Finance", None),
            ("Software Co-op (Fall 2027)", None),
            ("Marketing Placement 2027", None),
            ("Investment Banking Summer Analyst", None),
            ("Graduate Intern, Automation", Some(Intern)),
            ("Summer Internship Program", Some(Intern)),
            ("Internship Programme", Some(Intern)),
            (
                "Student Intern Program, Summer 2027 - Engineering",
                Some(Intern),
            ),
            ("Digital Producer Internships - Summer 2027", None),
            ("Finance Interns 2027", None),
            ("Industrial & Summer Placements, Civil Engineering", None),
            ("Veterinary Student Externship - Ohio", None),
            ("Summer Student Programme 2027", None),
            ("Working Students, Logistics", None),
            ("Werkstudent Recruiting (w/m/d)", None),
            ("Werkstudententätigkeit im Vertrieb", None),
            ("Pflichtpraktikum im Einkauf", None),
            ("Schülerpraktikant (m/w/d)", None),
            ("Stage - Chargé de communication (F/H)", None),
            ("STAGE - Assistant(e) Project Manager", None),
            ("Assistant Ingénieur Environnement en stage", None),
            ("MBO Stage Mechatronica", None),
            ("Chargé de recrutement F/H - Stage 6 mois", None),
            ("Receptionist turnante M/F STAGE", None),
            ("Opportunità di Stage", None),
            ("Stagiair Online Marketing", None),
            ("HR stagiair(e)", None),
            ("Estudiante en prácticas - Logística", None),
            ("Prácticas F&B Kitchen", None),
            ("Programa de Estágio 2027 - Engenharia", None),
            ("New Grad Software Engineer", None),
            ("New College Grad - Hardware Engineer", None),
            ("Recent Graduate, Policy Analyst", None),
            ("AI Research Engineer, New PhD Graduate", None),
            ("New Graduate Registered Nurse", None),
            ("Graduate Teacher of Mathematics", None),
            ("Graduate Programme 2027", Some(Entry)),
            ("Insurance Graduate Program", Some(Entry)),
            ("Data Analyst, Early Career", None),
            ("Early-Career Civil Engineer", None),
            ("Electrician Apprentice", Some(Entry)),
            ("Apprentice Plumber", Some(Entry)),
            ("Plumbing Apprenticeship", Some(Entry)),
            ("Management Trainee", Some(Entry)),
            ("Trainee Manager", None),
            ("Trainee Accountant", Some(Entry)),
            ("Junior Accountant", Some(Entry)),
            ("Jr. Graphic Designer", Some(Entry)),
            ("Junior Project Manager", Some(Entry)),
            ("Entry-Level Carpenter", None),
            ("Newly Qualified Teacher", None),
            ("Electrician Apprenticeship Program", Some(Entry)),
            ("Management Trainee Programme", Some(Entry)),
            ("Store Manager Trainee Program", None),
            ("Development Trainee Program - Finance", Some(Entry)),
            ("Industrial Trainees for Lean Manufacturing", None),
            ("Electrical Apprentices 2027", None),
            ("Plumbing Apprenticeships", None),
            ("Trainee Recruitment Consultant", Some(Entry)),
            ("Apprentice Administrator", None),
            ("Acoustics Graduate Consultant - Summer 2027", None),
            ("Graduate Specialist Program - Logistics", None),
            ("Berufsausbildung Mechatroniker (m/w/d)", None),
            ("Lehrausbildung Metalltechnik", None),
            ("Traineeprogramm zum Betriebsleiter (m/w/d)", None),
            ("Apprenti(e) Ingénieur Qualité F/H", None),
            ("Mid-Level Accountant", None),
            ("Software Engineer II", None),
            ("Architect - Intermediate", None),
            ("Senior Nurse", Some(Senior)),
            ("Sr. Accountant", Some(Senior)),
            ("Senior Electrician", Some(Senior)),
            ("Analista de Laboratório Sênior", None),
            ("Mid/Senior Backend Developer", None),
            ("Staff Software Engineer", None),
            ("Software Engineer, Staff", None),
            ("Principal Engineer", None),
            ("Principal Policy Adviser", None),
            ("Senior Recruiter, Early Career", Some(Senior)),
            ("Senior Campus Recruiter", Some(Senior)),
            ("Senior Care Assistant", None),
            ("Engineering Manager", None),
            ("Senior Product Manager", Some(Senior)),
            ("Director of Nursing", Some(Lead)),
            ("Head of Year 7", Some(Lead)),
            ("Head Teacher", None),
            ("Head Chef", None),
            ("VP, Finance", None),
            ("Vice President of Sales", Some(Lead)),
            ("Lead Electrician", None),
            ("Tech Lead", None),
            ("Shift Supervisor", None),
            ("Assistant Principal", None),
            ("Principal", None),
            ("Chief of Staff", None),
            ("University Programs Manager", None),
            ("Internship Program Manager", None),
            ("Intern Program Lead", None),
            ("Manager, Early Careers", None),
            ("Director, Graduate Admissions", None),
            ("Graduate Program Director", None),
            ("Apprenticeship Manager", None),
            ("Intern Program Manager (12 month contract)", None),
            ("Manager, Internship Program", None),
            ("Director of Internships", Some(Lead)),
            ("Park Section Supervisor - Pre-Apprenticeship Program", None),
            ("Stage Manager", None),
            ("Stage Operations Manager", None),
            ("Director of Job Placement", Some(Lead)),
            ("Director of Student Placement", Some(Lead)),
            ("Talent Manager, Permanent Placement", None),
            ("Assistant Manager - The Nags Head", None),
            ("Recruitment and Internship Coordinator", None),
            ("Coordinator, Internship Programs", None),
            ("Internship Program Assistant", None),
            ("Apprenticeship Assessor", None),
            ("Automotive Apprentice Trainer", None),
            ("Recruiter, Interns", None),
            ("Graduate Program Chair", None),
            ("Referral Placement Specialist", None),
            ("Account Executive, Early Stage", None),
            ("Test Engineer - Stage Fluids", None),
            ("Stage Technician", None),
            ("Mechanical Engineering Co-op", None),
            ("Data Analyst - Co-op", None),
            ("Pharmacist - Co-op", None),
            ("Lineworker - Electric Co-op", None),
            ("Stage Assistant RH (H/F)", None),
            ("Intermediate Architect", None),
            ("Operations Head", None),
            ("Registered Nurse, Intermediate Care Unit", None),
            ("Intermediate School Teacher", None),
            ("Research Nurse, Phase II", None),
            ("Social Worker - Family Placement", None),
            ("Foster Care Placement", None),
            ("Laborer - Concrete Placement", None),
            (
                "Registered Nurse - Martin Luther King Jr. Community Hospital",
                None,
            ),
            ("PA to the CEO", None),
            ("EA to CEO", None),
            ("Executive Assistant, Office of the CEO", None),
            ("Registered Nurse, Senior Care", None),
            ("Stage Rigger", None),
            ("Stage Rigger (m/f/d)", None),
            ("Customer Team Member - Co-op", None),
            ("Teacher of Science, Co-op Academy Leeds", None),
            ("Recruiter, Direct Placement", None),
            ("Chef - The Kings Head", None),
            ("Chef de Partie, Queens Head", None),
            ("Stage 2 Process Technician", None),
            ("Post-doctorant - tensions par apprentissage", None),
            ("Growth Stage Investor", None),
            ("Responsable de buenas prácticas", None),
            ("Ausbilder für Elektriker", None),
            ("Mitarbeiter für interne Logistik", None),
            ("Registered Nurse", None),
            ("Staff Nurse", None),
            ("Staff Accountant", None),
            ("Teacher of English", None),
            ("Electrician", None),
            ("Account Executive", None),
            ("Member of Technical Staff", None),
            ("Member of Data Science Staff", None),
            ("University Recruiter", None),
            ("Early Career Recruiter", None),
            ("Internship Coordinator", None),
            ("Placement Officer", None),
            ("Graduate Medical Education Coordinator", None),
            ("Executive Assistant to the CEO", None),
            ("Lead Generation Specialist", None),
            ("Caregiver, Senior Living", None),
            ("Junior High Science Teacher", None),
            ("Data Entry Clerk", None),
            ("Mid-Market Account Executive", None),
            ("International Tax Accountant", None),
            ("Internal Auditor", None),
            ("Apprenticeship Delivery Manager", None),
            ("Leitung Ausbildung (m/w/d)", None),
            ("Internship Development Manager", None),
            ("Junior/Senior Accountant", None),
            ("Junior/Senior High School Math Teacher", None),
            ("Senior School Teacher", None),
            ("Teacher, Senior School", None),
            ("Data Entry Staff", None),
            ("Staff Nurse - Product Safety", None),
            ("Principal, Lincoln High School", None),
            ("Elementary Principal", None),
            ("Registered Nurse, NICU Level III", None),
            ("Director's Driver", None),
            ("Director's Assistant", None),
            ("PA - CEO Office", None),
            ("Warehouse Operative (reports to Manager)", None),
            ("Retail Store Manager in Training", None),
            ("RN Case Manager", None),
            ("Account Manager", None),
            ("Relationship Manager", None),
            ("Customer Success Manager", None),
            ("Assistant to the Head of Sales", None),
            ("Executive Assistant, Director of Nursing", None),
            ("Chief Financial Officer", Some(Lead)),
            ("Head of People - Senior Living", Some(Lead)),
            ("Senior Software Engineer", Some(Senior)),
            ("", None),
        ];
        let wrong: Vec<_> = table
            .iter()
            .filter(|(title, want)| level_of(title) != *want)
            .map(|(title, want)| format!("{title:?}: want {want:?}, got {:?}", level_of(title)))
            .collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
