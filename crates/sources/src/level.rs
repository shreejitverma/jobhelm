//! How senior a role is, judged from its title alone.

use jobhelm_core::Level;

/// Words that make the word before them the subject of a job, not its level:
/// an "Internship Coordinator" is not an intern.
const SUBJECT_OF: &[&str] = &[
    "program",
    "programs",
    "programme",
    "programmes",
    "recruiter",
    "recruiting",
    "recruitment",
    "hiring",
    "talent",
    "coordinator",
    "manager",
    "director",
    "lead",
    "head",
    "officer",
    "specialist",
    "advisor",
    "adviser",
    "consultant",
    "counselor",
    "counsellor",
    "relations",
    "outreach",
    "supervisor",
    "mentor",
    "trainer",
    "partnerships",
];

/// The same after "graduate", which also names a part of a university.
const GRADUATE_SUBJECTS: &[&str] = &[
    "admissions",
    "affairs",
    "education",
    "housing",
    "life",
    "medical",
    "school",
    "schools",
    "studies",
    "student",
    "students",
];

/// Stands for a comma, bracket, dash, or slash between two parts of a title.
const BREAK: &str = "|";

/// Judges a role's level from its title, or `None` when the title does not say.
///
/// - A person who is an intern, trainee, apprentice, or junior is one whatever
///   else the title holds: "Product Manager Intern" is [`Level::Intern`].
/// - Otherwise a manager or senior word wins over campus wording: "University
///   Programs Manager" and "Internship Program Manager" are [`Level::Lead`].
/// - "Staff" means senior only in technical roles, never in "Staff Nurse".
///
/// Titles in English are covered, with the most common German, French,
/// Spanish, and Italian words for internships and apprenticeships.
#[must_use]
pub fn level_of(title: &str) -> Option<Level> {
    let title = Title::new(title);
    if title.any(Title::is_intern) {
        Some(Level::Intern)
    } else if title.any(Title::is_beginner) {
        Some(Level::Entry)
    } else if title.any(Title::is_lead) {
        Some(Level::Lead)
    } else if title.any(Title::is_senior) {
        Some(Level::Senior)
    } else if title.any(Title::is_graduate) {
        Some(Level::Entry)
    } else if title.any(Title::is_mid) {
        Some(Level::Mid)
    } else {
        None
    }
}

/// A title as lower-case words, with [`BREAK`] between its parts.
struct Title {
    words: Vec<String>,
}

impl Title {
    fn new(title: &str) -> Self {
        let title = title
            .to_lowercase()
            .replace(['\'', '\u{2019}', '.'], "")
            .replace(" - ", BREAK);
        let mut words: Vec<String> = Vec::new();
        for part in title.split([
            ',', ';', ':', '(', ')', '[', ']', '/', '|', '\u{2013}', '\u{2014}',
        ]) {
            let before = words.len();
            if before > 0 {
                words.push(BREAK.to_owned());
            }
            words.extend(
                part.split(|c: char| !c.is_alphanumeric())
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned),
            );
            if words.last().is_some_and(|last| last == BREAK) {
                words.pop();
            }
        }
        // "Assistant to the Director" says whom they help, not who they are.
        if let Some(to) = words.iter().position(|word| word == "to")
            && words
                .iter()
                .take(to)
                .any(|word| word == "assistant" || word == "aide" || word == "secretary")
        {
            words.truncate(to);
        }
        Self { words }
    }

    fn any(&self, test: impl Fn(&Self, usize) -> bool) -> bool {
        (0..self.words.len()).any(|i| test(self, i))
    }

    /// The word at `i`, or an empty one past either end.
    fn at(&self, i: usize) -> &str {
        self.words.get(i).map_or("", String::as_str)
    }

    fn before(&self, i: usize) -> &str {
        i.checked_sub(1).map_or("", |i| self.at(i))
    }

    /// Nothing follows in this part of the title.
    fn ends_at(&self, i: usize) -> bool {
        matches!(self.at(i), "" | BREAK)
    }

    fn has(&self, words: &[&str]) -> bool {
        self.words.iter().any(|word| words.contains(&word.as_str()))
    }

    /// The phrase ending before `next` names a topic, as in "Internship Programs Lead".
    fn is_subject(&self, next: usize) -> bool {
        SUBJECT_OF.contains(&self.at(next))
            || (self.at(next) == "and" && SUBJECT_OF.contains(&self.at(next + 2)))
    }

    fn is_intern(&self, i: usize) -> bool {
        let next = self.at(i + 1);
        let end = match self.at(i) {
            "intern" | "internship" | "werkstudent" | "werkstudentin" | "praktikum"
            | "praktikant" | "praktikantin" | "stagiaire" | "coop" | "becario" | "becaria"
            | "tirocinio" | "tirocinante" => i + 1,
            "working" if next == "student" => i + 2,
            "co" if next == "op" => i + 2,
            // Banks call their internships this.
            "summer" if matches!(next, "analyst" | "associate" | "student") => i + 2,
            "industrial" | "student" | "undergraduate" | "summer" | "sandwich" | "month"
            | "year"
                if next == "placement" =>
            {
                i + 2
            }
            "placement" if matches!(next, "student" | "year") => i + 2,
            "placement" if i > 0 && (self.ends_at(i + 1) || next.starts_with("20")) => i + 1,
            _ => return false,
        };
        !self.is_subject(end)
    }

    /// Beginners by role, whatever the role is called.
    fn is_beginner(&self, i: usize) -> bool {
        let next = self.at(i + 1);
        match self.at(i) {
            "apprentice" | "apprenticeship" | "traineeship" | "auszubildender"
            | "auszubildende" | "azubi" | "ausbildung" | "alternant" | "alternance" => {
                !self.is_subject(i + 1)
            }
            // "Trainee Manager" is learning to manage.
            "trainee" => next == "manager" || !self.is_subject(i + 1),
            "junior" | "jr" => !matches!(
                next,
                "high" | "school" | "college" | "varsity" | "achievement" | "league"
            ),
            "entry" => next == "level",
            _ => false,
        }
    }

    /// Beginners by where they come from. Senior and manager words win over these.
    fn is_graduate(&self, i: usize) -> bool {
        let next = self.at(i + 1);
        let end = match self.at(i) {
            "grad" | "grads" | "graduate" | "graduates" => i + 1,
            "ncg" | "nqt" | "ect" => return true,
            "newly" => return next == "qualified" || next == "licensed",
            "early" if next == "career" => i + 2,
            "campus" if matches!(next, "hire" | "hires") => i + 2,
            _ => return false,
        };
        // A "Graduate Program" is what a new graduate joins, unless someone runs it.
        let joins = matches!(self.at(end), "program" | "programme" | "scheme")
            && !self.is_subject(end + 1)
            && self.before(i) != "of";
        joins || !(self.is_subject(end) || GRADUATE_SUBJECTS.contains(&self.at(end)))
    }

    fn is_lead(&self, i: usize) -> bool {
        let next = self.at(i + 1);
        match self.at(i) {
            "manager" | "managers" | "mgr" | "director" | "directors" | "vp" | "svp" | "evp"
            | "avp" | "president" | "chief" | "ceo" | "cfo" | "coo" | "cto" | "cio" | "ciso"
            | "cmo" | "cpo" | "chro" | "supervisor" | "superintendent" | "foreman"
            | "forewoman" | "foreperson" | "dean" | "leader" | "headteacher" | "headmaster"
            | "headmistress" => true,
            "lead" => !matches!(
                next,
                "generation" | "gen" | "qualification" | "abatement" | "paint" | "time" | "hazard"
            ),
            "head" => {
                self.ends_at(i + 1)
                    || matches!(
                        next,
                        "of" | "chef"
                            | "coach"
                            | "teacher"
                            | "nurse"
                            | "librarian"
                            | "cashier"
                            | "gardener"
                    )
            }
            "managing" => matches!(next, "partner" | "editor" | "attorney" | "principal"),
            // A school's principal leads it; a principal engineer is senior.
            "principal" => self.words.len() == 1 || self.is_school_principal(i),
            _ => false,
        }
    }

    fn is_school_principal(&self, i: usize) -> bool {
        matches!(
            self.before(i),
            "vice" | "assistant" | "deputy" | "school" | "academy" | "resident" | "founding"
        ) && !self.is_technical()
    }

    fn is_senior(&self, i: usize) -> bool {
        let next = self.at(i + 1);
        match self.at(i) {
            "senior" => {
                let about_age = matches!(
                    next,
                    "living"
                        | "center"
                        | "centre"
                        | "citizen"
                        | "citizens"
                        | "services"
                        | "housing"
                        | "community"
                        | "home"
                        | "homes"
                        | "companion"
                        | "high"
                        | "helpers"
                );
                // "Senior Care Aide" looks after older people; a "Senior Care Assistant" is senior.
                let care = next == "care"
                    && matches!(
                        self.at(i + 2),
                        "aide" | "giver" | "companion" | "center" | "centre"
                    );
                !about_age && !care
            }
            "sr" | "distinguished" => true,
            "principal" => !self.is_lead(i),
            "staff" => self.at(0) != "member" && next != "augmentation" && self.is_technical(),
            _ => false,
        }
    }

    fn is_technical(&self) -> bool {
        self.has(&[
            "engineer",
            "engineering",
            "scientist",
            "developer",
            "designer",
            "architect",
            "programmer",
            "researcher",
            "technologist",
            "sre",
            "software",
            "data",
            "product",
        ])
    }

    fn is_mid(&self, i: usize) -> bool {
        match self.at(i) {
            "mid" => {
                self.ends_at(i + 1)
                    || matches!(self.at(i + 1), "level" | "weight" | "career" | "senior")
            }
            "midlevel" | "midweight" | "intermediate" | "ii" | "iii" => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(clippy::too_many_lines, reason = "one table")]
    fn levels_from_titles() {
        use Level::{Entry, Intern, Lead, Mid, Senior};
        let table: &[(&str, Option<Level>)] = &[
            // Internships and placements.
            ("Software Engineer Intern", Some(Intern)),
            ("2027 Summer Internship - Finance", Some(Intern)),
            ("Product Manager Intern", Some(Intern)),
            ("Product Manager Internship (Summer 2027)", Some(Intern)),
            ("Nursing Internship", Some(Intern)),
            ("Working Student - Marketing", Some(Intern)),
            ("Working Student Marketing", Some(Intern)),
            ("Intern, Program Management", Some(Intern)),
            ("Werkstudent (m/w/d) Buchhaltung", Some(Intern)),
            ("Praktikum Personalwesen", Some(Intern)),
            ("Industrial Placement - Chemistry", Some(Intern)),
            ("12-Month Placement, Supply Chain", Some(Intern)),
            ("Marketing Placement 2027", Some(Intern)),
            ("Mechanical Engineering Co-op", Some(Intern)),
            ("Investment Banking Summer Analyst", Some(Intern)),
            ("Graduate Intern, Automation", Some(Intern)),
            // First jobs.
            ("New Grad Software Engineer", Some(Entry)),
            ("New College Grad - Hardware Engineer", Some(Entry)),
            ("Recent Graduate, Policy Analyst", Some(Entry)),
            ("AI Research Engineer, New PhD Graduate", Some(Entry)),
            ("New Graduate Registered Nurse", Some(Entry)),
            ("Graduate Teacher of Mathematics", Some(Entry)),
            ("Graduate Programme 2027", Some(Entry)),
            ("Insurance Graduate Program", Some(Entry)),
            ("Data Analyst, Early Career", Some(Entry)),
            ("Early-Career Civil Engineer", Some(Entry)),
            ("Electrician Apprentice", Some(Entry)),
            ("Apprentice Plumber", Some(Entry)),
            ("Plumbing Apprenticeship", Some(Entry)),
            ("Management Trainee", Some(Entry)),
            ("Trainee Manager", Some(Entry)),
            ("Trainee Accountant", Some(Entry)),
            ("Junior Accountant", Some(Entry)),
            ("Jr. Graphic Designer", Some(Entry)),
            ("Junior Project Manager", Some(Entry)),
            ("Entry-Level Carpenter", Some(Entry)),
            ("Newly Qualified Teacher", Some(Entry)),
            // Middle.
            ("Mid-Level Accountant", Some(Mid)),
            ("Software Engineer II", Some(Mid)),
            ("Intermediate Architect", Some(Mid)),
            // Senior.
            ("Senior Nurse", Some(Senior)),
            ("Sr. Accountant", Some(Senior)),
            ("Senior Electrician", Some(Senior)),
            ("Mid/Senior Backend Developer", Some(Senior)),
            ("Staff Software Engineer", Some(Senior)),
            ("Software Engineer, Staff", Some(Senior)),
            ("Principal Engineer", Some(Senior)),
            ("Principal Policy Adviser", Some(Senior)),
            ("Senior Recruiter, Early Career", Some(Senior)),
            ("Senior Campus Recruiter", Some(Senior)),
            ("Senior Care Assistant", Some(Senior)),
            // Leaders.
            ("Engineering Manager", Some(Lead)),
            ("Senior Product Manager", Some(Lead)),
            ("Director of Nursing", Some(Lead)),
            ("Head of Year 7", Some(Lead)),
            ("Head Teacher", Some(Lead)),
            ("Head Chef", Some(Lead)),
            ("VP, Finance", Some(Lead)),
            ("Vice President of Sales", Some(Lead)),
            ("Lead Electrician", Some(Lead)),
            ("Tech Lead", Some(Lead)),
            ("Shift Supervisor", Some(Lead)),
            ("Assistant Principal", Some(Lead)),
            ("Principal", Some(Lead)),
            ("Chief of Staff", Some(Lead)),
            // Senior and manager words win over campus and program wording.
            ("University Programs Manager", Some(Lead)),
            ("Internship Program Manager", Some(Lead)),
            ("Intern Program Lead", Some(Lead)),
            ("Manager, Early Careers", Some(Lead)),
            ("Director, Graduate Admissions", Some(Lead)),
            ("Graduate Program Director", Some(Lead)),
            ("Apprenticeship Manager", Some(Lead)),
            // The title does not say.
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
