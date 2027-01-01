//! How senior a role is, judged from its title alone.

use jobhelm_core::Level;

use crate::fold::fold;

/// Words that make a programme for learners the subject of a job, not its
/// level: an "Internship Coordinator" is not an intern.
const RUNS_PROGRAMMES: &[&str] = &[
    "administrator",
    "adviser",
    "advisor",
    "assessor",
    "consultant",
    "coordinator",
    "counselor",
    "counsellor",
    "director",
    "head",
    "hiring",
    "instructor",
    "lead",
    "manager",
    "mentor",
    "officer",
    "outreach",
    "partnerships",
    "recruiter",
    "recruiting",
    "recruitment",
    "relations",
    "specialist",
    "supervisor",
    "talent",
    "trainer",
    "tutor",
];

/// The same after a word for the learners themselves. A "Graduate Consultant"
/// is a graduate, unlike a "Graduate Recruiter".
const LOOKS_AFTER_LEARNERS: &[&str] = &[
    "adviser",
    "advisor",
    "coordinator",
    "counselor",
    "counsellor",
    "director",
    "head",
    "hiring",
    "instructor",
    "lead",
    "manager",
    "mentor",
    "outreach",
    "partnerships",
    "recruiter",
    "recruiting",
    "recruitment",
    "relations",
    "supervisor",
    "talent",
    "trainer",
];

/// More words that, after "program", name the person who runs it.
const AFTER_PROGRAMME: &[&str] = &[
    "analyst",
    "assistant",
    "associate",
    "chair",
    "executive",
    "liaison",
    "operations",
    "owner",
    "planner",
    "representative",
    "support",
];

/// Words for interns that are never about someone else, folded. German and
/// Dutch compounds are found by their ending.
const INTERNS: &[&str] = &[
    "becaria",
    "becarias",
    "becario",
    "becarios",
    "estagiaria",
    "estagiario",
    "estagio",
    "estagios",
    "stagiair",
    "stagiaire",
    "stagiaires",
    "stagiairs",
    "tirocinante",
    "tirocinio",
    "praktyki",
    "praktykant",
    "stazysta",
    "stazystka",
];

/// The same for apprentices and trainees.
const APPRENTICES: &[&str] = &[
    "alternance",
    "alternant",
    "alternante",
    "aprendiz",
    "apprenti",
    "apprentie",
    "apprenties",
    "apprentis",
    "apprentissage",
    "ausbildung",
    "ausbildungsberuf",
    "ausbildungsplatz",
    "ausbildungsprogramm",
    "auszubildende",
    "auszubildenden",
    "auszubildender",
    "azubi",
    "azubis",
    "berufsausbildung",
    "lehrausbildung",
    "traineeprogramm",
    "traineeprogramma",
];

/// Words in a title that starts with "stage" when its employer writes French,
/// Dutch, or Italian. Without one it is the English word, as in "Stage Rigger".
const NOT_ENGLISH: &[&str] = &[
    "aupres", "bij", "chez", "dans", "de", "des", "di", "du", "een", "en", "et", "h", "het", "la",
    "le", "les", "maanden", "mesi", "mois", "per", "pour", "presso", "v", "van", "voor",
];

/// What follows "stage" when it is the English word even so, as in "Stage
/// Manager (H/F)".
const ENGLISH_STAGE: &[&str] = &[
    "carpenter",
    "crew",
    "design",
    "designer",
    "director",
    "door",
    "electrician",
    "fluid",
    "fluids",
    "hand",
    "hands",
    "lighting",
    "management",
    "manager",
    "separation",
    "supervisor",
    "tech",
    "technician",
];

/// Words before "placement" when it is about finding work or homes for others.
const PLACES_OTHERS: &[&str] = &[
    "adoption",
    "career",
    "child",
    "direct",
    "executive",
    "foster",
    "job",
    "perm",
    "permanent",
    "staff",
    "temp",
    "temporary",
];

/// What follows "Co-op" when it is the name of the employer.
const CO_OP_NAMES: &[&str] = &[
    "academies",
    "academy",
    "bank",
    "food",
    "foods",
    "funeralcare",
    "group",
    "insurance",
    "legal",
    "store",
    "stores",
    "supermarket",
];

/// Words of a title that has the employer after a dash: "Team Member - Co-op".
const CO_OP_JOBS: &[&str] = &[
    "cashier", "funeral", "member", "shop", "store", "teacher", "teaching",
];

/// Inns are called "The Kings Head" and the like.
const INN_HEADS: &[&str] = &[
    "bears", "boars", "bulls", "dukes", "horses", "kings", "lambs", "nags", "queens", "saracens",
    "stags", "turks",
];

/// What follows "graduate" when it names a part of a university.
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

/// The version of [`level_of`]. Raise it with every change to what it answers,
/// so that stored jobs are looked at again.
pub const LEVEL_RULE: u32 = 3;

/// Judges a role's level from its title, or `None` when the title does not say.
///
/// - A person who is an intern, trainee, apprentice, or junior is one whatever
///   else the title holds: "Product Manager Intern" is [`Level::Intern`].
/// - Otherwise a manager or senior word wins over campus wording: "University
///   Programs Manager" and "Internship Program Manager" are [`Level::Lead`].
/// - "Staff" means senior only in technical roles, never in "Staff Nurse".
///
/// - An internship, apprenticeship, or trainee programme is something one joins,
///   unless the title is about running it.
///
/// Titles in English are covered, with the most common words for internships
/// and apprenticeships in German, French, Dutch, Spanish, Portuguese, Italian,
/// and Polish.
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
    /// It has letters that English does not.
    is_accented: bool,
}

impl Title {
    fn new(title: &str) -> Self {
        let is_accented = title.chars().any(|c| c.is_alphabetic() && !c.is_ascii());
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
                    .map(fold),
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
        Self { words, is_accented }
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

    /// The phrase from `i` to before `end`, such as "internship", is what the
    /// job is about rather than the job. `runs` are the words that say so.
    fn is_topic(&self, i: usize, end: usize, runs: &[&str]) -> bool {
        match self.at(end) {
            // Several programmes are what someone looks after.
            "programs" | "programmes" => true,
            // One programme is something to join, unless someone runs it.
            "program" | "programme" | "programm" | "programma" | "scheme" => {
                let next = self.at(end + 1);
                self.is_led_before(i)
                    || RUNS_PROGRAMMES.contains(&next)
                    || AFTER_PROGRAMME.contains(&next)
            }
            "and" => runs.contains(&self.at(end + 2)),
            next => runs.contains(&next),
        }
    }

    /// An earlier part names who is in charge: "Manager, Internship Program",
    /// "Director of Internships". In "Store Manager Trainee" they are one phrase.
    fn is_led_before(&self, i: usize) -> bool {
        let words = &self.words[..i.min(self.words.len())];
        let apart = words
            .iter()
            .rposition(|word| matches!(word.as_str(), BREAK | "of" | "for"));
        apart.is_some_and(|apart| {
            words[..apart]
                .iter()
                .any(|word| RUNS_PROGRAMMES.contains(&word.as_str()))
        })
    }

    /// "Director of Student Placement" looks after the placements.
    fn is_in_charge_of(&self, i: usize) -> bool {
        let words = &self.words[..i.min(self.words.len())];
        let of = words.iter().rposition(|word| word == "of");
        of.is_some_and(|of| !words[of..].iter().any(|word| word == BREAK) && self.is_led_before(i))
    }

    /// "Co-op", whose last word is before `end`, is the employer and not a job
    /// for students.
    fn is_co_op_name(&self, i: usize, end: usize) -> bool {
        CO_OP_NAMES.contains(&self.at(end))
            || (self.starts_at(i) && self.ends_at(end) && self.has(CO_OP_JOBS))
    }

    /// "Head" is the end of a name such as "The Kings Head".
    fn is_inn(&self, i: usize) -> bool {
        let part = self.words[..i].iter().rposition(|word| word == BREAK);
        INN_HEADS.contains(&self.before(i)) || self.at(part.map_or(0, |part| part + 1)) == "the"
    }

    /// The word starts its part of the title.
    fn starts_at(&self, i: usize) -> bool {
        matches!(self.before(i), "" | BREAK)
    }

    fn is_intern(&self, i: usize) -> bool {
        let (word, next, before) = (self.at(i), self.at(i + 1), self.before(i));
        if INTERNS.contains(&word)
            || word.starts_with("werkstud")
            || word.contains("praktikum")
            || word.contains("praktikant")
        {
            return true;
        }
        match word {
            "intern" => !self.is_topic(i, i + 1, LOOKS_AFTER_LEARNERS),
            "interns" | "internships" | "externships" | "placements" => {
                !self.is_led_before(i) && !self.is_topic(i, i + 1, RUNS_PROGRAMMES)
            }
            "internship" | "externship" => !self.is_topic(i, i + 1, RUNS_PROGRAMMES),
            "coop" => !self.is_topic(i, i + 1, RUNS_PROGRAMMES) && !self.is_co_op_name(i, i + 1),
            "co" if next == "op" || next == "ops" => {
                !self.is_topic(i, i + 2, RUNS_PROGRAMMES) && !self.is_co_op_name(i, i + 2)
            }
            "working" => matches!(next, "student" | "students"),
            // Banks call their internships this.
            "summer" if matches!(next, "analyst" | "associate" | "student") => {
                !self.is_topic(i, i + 2, LOOKS_AFTER_LEARNERS)
            }
            "industrial" | "student" | "undergraduate" | "summer" | "sandwich" | "month"
            | "year"
                if next == "placement" =>
            {
                !self.is_topic(i, i + 2, RUNS_PROGRAMMES) && !self.is_in_charge_of(i)
            }
            "placement" if matches!(next, "student" | "year") => true,
            "placement" => {
                i > 0
                    && (self.ends_at(i + 1) || next.starts_with("20"))
                    && !PLACES_OTHERS.contains(&before)
                    && !self.is_in_charge_of(i)
            }
            // French and Dutch for internship, where their employers write it.
            "stage" if self.starts_at(i) => {
                // "Stage 6 mois" lasts six months; "Stage 2" is a step.
                let numbered = next.starts_with(|c: char| c.is_ascii_digit());
                let months = matches!(self.at(i + 2), "mois" | "mesi" | "months" | "maanden");
                let foreign = self.is_accented || self.has(NOT_ENGLISH);
                !ENGLISH_STAGE.contains(&next)
                    && (self.ends_at(i + 1) || foreign)
                    && (!numbered || months)
            }
            // Also at the end of a French "(H/F) STAGE".
            "stage" => matches!(
                before,
                "de" | "di"
                    | "en"
                    | "f"
                    | "h"
                    | "hbo"
                    | "jaars"
                    | "mbo"
                    | "meewerk"
                    | "mlo"
                    | "wo"
                    | "x"
            ),
            "meewerkstage" | "afstudeerstage" => true,
            // Spanish: "Estudiante en prácticas", but not "buenas prácticas".
            "practicas" => self.starts_at(i) || before == "en",
            _ => false,
        }
    }

    /// Beginners by role, whatever the role is called.
    fn is_beginner(&self, i: usize) -> bool {
        let next = self.at(i + 1);
        let word = self.at(i);
        // "Par apprentissage" is machine learning, among others.
        if APPRENTICES.contains(&word) && self.before(i) != "par" {
            return true;
        }
        match word {
            "apprentice" => !self.is_topic(i, i + 1, LOOKS_AFTER_LEARNERS),
            // A "Trainee Manager" is learning to manage.
            "trainee" => !self.is_topic(i, i + 1, &["coordinator"]),
            "apprentices" | "trainees" | "apprenticeships" | "traineeships" => {
                !self.is_led_before(i) && !self.is_topic(i, i + 1, RUNS_PROGRAMMES)
            }
            "apprenticeship" | "traineeship" => !self.is_topic(i, i + 1, RUNS_PROGRAMMES),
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
        match self.at(i) {
            "grad" | "grads" | "graduate" | "graduates" => {
                !self.is_topic(i, i + 1, LOOKS_AFTER_LEARNERS) && !GRADUATE_SUBJECTS.contains(&next)
            }
            "ncg" | "nqt" | "ect" => true,
            "newly" => next == "qualified" || next == "licensed",
            "early" if next == "career" => !self.is_topic(i, i + 2, RUNS_PROGRAMMES),
            "campus" if matches!(next, "hire" | "hires") => {
                !self.is_topic(i, i + 2, RUNS_PROGRAMMES)
            }
            _ => false,
        }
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
                (self.ends_at(i + 1) && !self.is_inn(i))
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
            ("Summer Internship Program", Some(Intern)),
            ("Internship Programme", Some(Intern)),
            (
                "Student Intern Program, Summer 2027 - Engineering",
                Some(Intern),
            ),
            ("Digital Producer Internships - Summer 2027", Some(Intern)),
            ("Finance Interns 2027", Some(Intern)),
            (
                "Industrial & Summer Placements, Civil Engineering",
                Some(Intern),
            ),
            ("Veterinary Student Externship - Ohio", Some(Intern)),
            ("Summer Student Programme 2027", Some(Intern)),
            ("Working Students, Logistics", Some(Intern)),
            ("Werkstudent Recruiting (w/m/d)", Some(Intern)),
            ("Werkstudententätigkeit im Vertrieb", Some(Intern)),
            ("Pflichtpraktikum im Einkauf", Some(Intern)),
            ("Schülerpraktikant (m/w/d)", Some(Intern)),
            ("Stage - Chargé de communication (F/H)", Some(Intern)),
            ("STAGE - Assistant(e) Project Manager", Some(Intern)),
            ("Assistant Ingénieur Environnement en stage", Some(Intern)),
            ("MBO Stage Mechatronica", Some(Intern)),
            ("Chargé de recrutement F/H - Stage 6 mois", Some(Intern)),
            ("Receptionist turnante M/F STAGE", Some(Intern)),
            ("Opportunità di Stage", Some(Intern)),
            ("Stage Assistant RH (H/F)", Some(Intern)),
            ("Stage Développeur Web", Some(Intern)),
            ("Stage Marketing bij een bank", Some(Intern)),
            ("Data Analyst - Co-op", Some(Intern)),
            ("Stagiair Online Marketing", Some(Intern)),
            ("HR stagiair(e)", Some(Intern)),
            ("Estudiante en prácticas - Logística", Some(Intern)),
            ("Prácticas F&B Kitchen", Some(Intern)),
            ("Programa de Estágio 2027 - Engenharia", Some(Intern)),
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
            ("Electrician Apprenticeship Program", Some(Entry)),
            ("Management Trainee Programme", Some(Entry)),
            ("Store Manager Trainee Program", Some(Entry)),
            ("Development Trainee Program - Finance", Some(Entry)),
            ("Industrial Trainees for Lean Manufacturing", Some(Entry)),
            ("Electrical Apprentices 2027", Some(Entry)),
            ("Plumbing Apprenticeships", Some(Entry)),
            ("Trainee Recruitment Consultant", Some(Entry)),
            ("Apprentice Administrator", Some(Entry)),
            ("Acoustics Graduate Consultant - Summer 2027", Some(Entry)),
            ("Graduate Specialist Program - Logistics", Some(Entry)),
            ("Berufsausbildung Mechatroniker (m/w/d)", Some(Entry)),
            ("Lehrausbildung Metalltechnik", Some(Entry)),
            ("Traineeprogramm zum Betriebsleiter (m/w/d)", Some(Entry)),
            ("Apprenti(e) Ingénieur Qualité F/H", Some(Entry)),
            // Middle.
            ("Mid-Level Accountant", Some(Mid)),
            ("Software Engineer II", Some(Mid)),
            ("Intermediate Architect", Some(Mid)),
            // Senior.
            ("Senior Nurse", Some(Senior)),
            ("Sr. Accountant", Some(Senior)),
            ("Senior Electrician", Some(Senior)),
            ("Analista de Laboratório Sênior", Some(Senior)),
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
            ("Intern Program Manager (12 month contract)", Some(Lead)),
            ("Manager, Internship Program", Some(Lead)),
            ("Director of Internships", Some(Lead)),
            (
                "Park Section Supervisor - Pre-Apprenticeship Program",
                Some(Lead),
            ),
            ("Stage Manager", Some(Lead)),
            ("Stage Operations Manager", Some(Lead)),
            ("Director of Job Placement", Some(Lead)),
            ("Director of Student Placement", Some(Lead)),
            ("Talent Manager, Permanent Placement", Some(Lead)),
            ("Operations Head", Some(Lead)),
            ("Assistant Manager - The Nags Head", Some(Lead)),
            // The title does not say.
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
