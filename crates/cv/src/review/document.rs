//! The shape of a CV: lines, headings, sections, and points.

use crate::model::{CvPlace, CvText};
use crate::review::dates::{self, DateRange};
use crate::words::{count_words, excerpt, fold, tokens};

/// What a section holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    /// Before the first heading: name and contact details.
    Top,
    Contact,
    Summary,
    Experience,
    Volunteering,
    Projects,
    Education,
    Certifications,
    Skills,
    Languages,
    Publications,
    Personal,
    Other,
}

impl Section {
    /// Sections that say what the person did.
    pub(super) const fn shows_work(self) -> bool {
        matches!(self, Self::Experience | Self::Volunteering | Self::Projects)
    }
}

/// Headings that software and readers know, in folded form and without a plural ending.
const HEADINGS: &[(Section, &[&str])] = &[
    (
        Section::Contact,
        &[
            "contact",
            "contact detail",
            "contact information",
            "contact info",
            "personal detail and contact",
        ],
    ),
    (
        Section::Summary,
        &[
            "summary",
            "profile",
            "professional summary",
            "professional profile",
            "personal profile",
            "personal statement",
            "career summary",
            "career profile",
            "career objective",
            "objective",
            "about",
            "about me",
            "overview",
            "executive summary",
            "summary of qualification",
            "introduction",
            "key achievement",
            "career highlight",
            "highlight",
            "professional objective",
        ],
    ),
    (
        Section::Experience,
        &[
            "experience",
            "work experience",
            "professional experience",
            "employment",
            "employment history",
            "work history",
            "career history",
            "relevant experience",
            "employment experience",
            "job history",
            "professional background",
            "work",
            "internship",
            "placement",
            "clinical placement",
            "teaching practice",
            "work placement",
            "professional history",
            "military service",
            "military experience",
            "other experience",
            "earlier experience",
            "additional experience",
            "previous employment",
            "previous experience",
            "current employment",
            "industry experience",
            "apprenticeship",
            "career",
            "appointment",
            "academic appointment",
            "position held",
            "student teaching",
            "clinical rotation",
            "earlier career",
            "freelance work",
            "credit",
            "performance",
        ],
    ),
    (
        Section::Volunteering,
        &[
            "volunteering",
            "volunteer",
            "volunteer work",
            "volunteer experience",
            "voluntary work",
            "voluntary experience",
            "community",
            "community service",
            "community involvement",
            "leadership",
            "activity",
            "extracurricular activity",
            "extra curricular activity",
            "leadership and activity",
            "position of responsibility",
            "leadership experience",
            "student activity",
            "campu involvement",
        ],
    ),
    (
        Section::Projects,
        &[
            "project",
            "personal project",
            "academic project",
            "selected project",
            "key project",
            "portfolio",
            "research",
            "research experience",
            "research project",
            "exhibition",
            "case study",
            "university project",
            "school project",
            "open source",
        ],
    ),
    (
        Section::Education,
        &[
            "education",
            "academic background",
            "academic qualification",
            "academic history",
            "educational background",
            "education and qualification",
            "education and training",
            "qualification",
            "professional qualification",
            "relevant coursework",
            "coursework",
            "school",
            "study",
            "qualification and training",
            "academic",
        ],
    ),
    (
        Section::Certifications,
        &[
            "certification",
            "certificate",
            "license",
            "licence",
            "registration",
            "professional registration",
            "training",
            "training and development",
            "professional development",
            "continuing education",
            "course",
            "accreditation",
            "professional membership",
            "membership",
            "affiliation",
            "professional affiliation",
            "ticket",
            "card",
            "credential",
            "continuing professional development",
            "cpd",
        ],
    ),
    (
        Section::Skills,
        &[
            "skill",
            "key skill",
            "core skill",
            "technical skill",
            "professional skill",
            "soft skill",
            "hard skill",
            "core competency",
            "competency",
            "key competency",
            "area of expertise",
            "expertise",
            "technology",
            "tool",
            "technical proficiency",
            "proficiency",
            "computer skill",
            "it skill",
            "other skill",
            "additional skill",
            "transferable skill",
            "relevant skill",
            "strength",
            "key strength",
            "software",
            "ability",
            "specialty",
            "area of competence",
            "equipment",
        ],
    ),
    (Section::Languages, &["language", "language skill"]),
    (
        Section::Publications,
        &[
            "publication",
            "selected publication",
            "paper",
            "conference",
            "presentation",
            "talk",
            "patent",
            "grant",
            "book",
            "journal article",
            "teaching and research",
        ],
    ),
    (
        Section::Personal,
        &[
            "personal detail",
            "personal information",
            "personal data",
            "personal",
        ],
    ),
    (
        Section::Other,
        &[
            "interest",
            "hobby",
            "hobby and interest",
            "reference",
            "referee",
            "award",
            "honor",
            "honour",
            "achievement",
            "award and honor",
            "honor and award",
            "additional information",
            "other information",
            "other",
            "accomplishment",
            "recommendation",
            "testimonial",
            "link",
            "availability",
            "personal interest",
            "accolade",
            "scholarship",
            "press",
        ],
    ),
];

/// The section a heading names, if software is likely to know it.
fn known_heading(text: &str, looks_like_heading: bool) -> Option<Section> {
    let words: Vec<String> = tokens(text).into_iter().map(|token| token.stem).collect();
    let exact = |words: &[String]| {
        let joined = words.join(" ");
        HEADINGS
            .iter()
            .find(|(_, names)| names.contains(&joined.as_str()))
            .map(|&(section, _)| section)
    };
    if words.is_empty() || words.len() > 7 {
        return None;
    }
    if let Some(section) = exact(&words) {
        return Some(section);
    }
    // "Skills and Interests", "Education & Certifications": each part has to be a heading.
    let parts: Vec<&[String]> = words
        .split(|word| word == "and")
        .filter(|part| !part.is_empty())
        .collect();
    let spaced: Vec<&str> = text.split(['&', '/', '|', ',', '+']).collect();
    if parts.len() > 1
        && let Some(first) = all_known(parts.iter().map(|part| exact(part)))
    {
        return Some(first);
    }
    if spaced.len() > 1 {
        let sections = spaced.iter().map(|part| {
            exact(
                &tokens(part)
                    .into_iter()
                    .map(|token| token.stem)
                    .collect::<Vec<_>>(),
            )
        });
        if let Some(first) = all_known(sections) {
            return Some(first);
        }
    }
    // "Clinical Experience", "Laboratory Skills", "Registration and Training".
    if !looks_like_heading || words.len() > 5 {
        return None;
    }
    match words.last().map(String::as_str) {
        Some("experience" | "employment") => Some(Section::Experience),
        Some("skill" | "competency" | "proficiency") => Some(Section::Skills),
        Some("project") => Some(Section::Projects),
        Some("education" | "qualification") => Some(Section::Education),
        Some(
            "certification" | "certificate" | "licence" | "license" | "training" | "registration"
            | "membership",
        ) => Some(Section::Certifications),
        Some("publication") => Some(Section::Publications),
        Some("volunteering") => Some(Section::Volunteering),
        _ => None,
    }
}

/// The first section, when every part is known.
fn all_known(mut sections: impl Iterator<Item = Option<Section>>) -> Option<Section> {
    let first = sections.next()??;
    sections.all(|section| section.is_some()).then_some(first)
}

/// One line of the text.
#[derive(Debug)]
pub(super) struct Line<'a> {
    /// Counted from 1.
    pub number: u32,
    pub text: &'a str,
    /// Index into [`Document::sections`].
    pub section: usize,
    pub heading: bool,
}

/// A section, from its heading to the next.
#[derive(Debug)]
pub(super) struct SectionInfo {
    pub kind: Section,
    pub title: String,
}

/// A heading with something wrong with it.
#[derive(Debug)]
pub(super) struct OddHeading {
    pub line: usize,
    /// What it seems to say.
    pub meant: &'static str,
    /// The letters are spaced out, rather than misspelled.
    pub spaced: bool,
}

/// A bullet point or a paragraph, with its wrapped lines joined.
#[derive(Debug)]
pub(super) struct Item {
    /// Index of its first line.
    pub line: usize,
    pub text: String,
    pub bullet: bool,
    pub section: Section,
}

/// A CV, taken apart.
#[derive(Debug)]
pub(super) struct Document<'a> {
    pub cv: &'a CvText,
    pub lines: Vec<Line<'a>>,
    pub sections: Vec<SectionInfo>,
    pub odd_headings: Vec<OddHeading>,
    pub items: Vec<Item>,
    /// Date ranges, with the index of the line each is on.
    pub ranges: Vec<(usize, DateRange)>,
    /// Jobs that say how long they lasted and not when, in months, with their line.
    pub durations: Vec<(usize, i32)>,
    pub words: usize,
    /// False when the text is mostly in another language than English.
    pub english: bool,
}

impl<'a> Document<'a> {
    pub(super) fn new(cv: &'a CvText, this_year: i32) -> Self {
        let english = is_english(&cv.text);
        let mut document = Self {
            cv,
            lines: Vec::new(),
            sections: vec![SectionInfo {
                kind: Section::Top,
                title: String::new(),
            }],
            odd_headings: Vec::new(),
            items: Vec::new(),
            ranges: Vec::new(),
            durations: Vec::new(),
            words: count_words(&cv.text),
            english,
        };
        document.read_lines();
        document.read_items();
        for (index, line) in document.lines.iter().enumerate() {
            document.ranges.extend(
                dates::ranges(line.text, this_year)
                    .into_iter()
                    .map(|range| (index, range)),
            );
        }
        document.durations = document
            .lines
            .iter()
            .enumerate()
            .filter(|(index, line)| {
                let is_title = !line.heading
                    && !line.text.starts_with("- ")
                    && !line.text.trim_end().ends_with('.')
                    && count_words(line.text) <= 16;
                is_title && document.section_of(*index).shows_work()
            })
            .filter(|(index, _)| !document.ranges.iter().any(|(line, _)| line == index))
            .filter_map(|(index, line)| Some((index, dates::duration(line.text)?)))
            .collect();
        document
    }

    fn read_lines(&mut self) {
        let mut after_blank = true;
        for (index, text) in self.cv.text.lines().enumerate() {
            let heading = if index == 0 {
                None
            } else {
                heading(text, after_blank)
            };
            let is_heading = heading.is_some();
            match heading {
                Some(Heading::Known(kind)) => self.start_section(kind, text),
                Some(Heading::Odd {
                    kind,
                    meant,
                    spaced,
                }) => {
                    self.odd_headings.push(OddHeading {
                        line: index,
                        meant,
                        spaced,
                    });
                    self.start_section(kind, text);
                }
                None => {}
            }
            after_blank = text.trim().is_empty();
            self.lines.push(Line {
                number: u32::try_from(index + 1).unwrap_or(u32::MAX),
                text,
                section: self.sections.len() - 1,
                heading: is_heading,
            });
        }
    }

    fn start_section(&mut self, kind: Section, text: &str) {
        let title = text.split_once(':').map_or(text, |(title, _)| title);
        self.sections.push(SectionInfo {
            kind,
            title: excerpt(title, 60),
        });
    }

    fn read_items(&mut self) {
        let mut open: Option<Item> = None;
        for (index, line) in self.lines.iter().enumerate() {
            let text = line.text.trim();
            let bullet = text.strip_prefix("- ");
            if text.is_empty() || line.heading {
                self.items.extend(open.take());
                continue;
            }
            let goes_on = bullet.is_none()
                && open.as_ref().is_some_and(|item| {
                    let wrapped = self.lines[index - 1].text.chars().count() >= 60;
                    text.starts_with(char::is_lowercase)
                        || (!item.bullet && wrapped && dates::find(text).is_empty())
                });
            match &mut open {
                Some(item) if goes_on => {
                    item.text.push(' ');
                    item.text.push_str(text);
                }
                _ => {
                    self.items.extend(open.take());
                    open = Some(Item {
                        line: index,
                        text: bullet.unwrap_or(text).to_owned(),
                        bullet: bullet.is_some(),
                        section: self.sections[line.section].kind,
                    });
                }
            }
        }
        self.items.extend(open);
    }

    pub(super) fn section_of(&self, line: usize) -> Section {
        self.sections[self.lines[line].section].kind
    }

    pub(super) fn has(&self, kinds: &[Section]) -> bool {
        self.sections
            .iter()
            .any(|section| kinds.contains(&section.kind))
    }

    pub(super) fn place(&self, line: usize) -> CvPlace {
        let line = &self.lines[line];
        CvPlace {
            line: line.number,
            section: self.sections[line.section].title.clone(),
            excerpt: excerpt(line.text, 90),
        }
    }

    /// The line of a job that starts a year or more after everything before it had ended.
    /// Study, volunteering, and a break that is written down all fill the time between.
    pub(super) fn gap(&self) -> Option<usize> {
        let mut spans: Vec<(i32, i32, usize)> = self
            .ranges
            .iter()
            .filter(|(_, range)| range.start <= range.end)
            .map(|(line, range)| (range.start, range.end, *line))
            .collect();
        spans.sort_unstable();
        let mut until: Option<i32> = None;
        for (start, end, line) in spans {
            let is_job = self.section_of(line) == Section::Experience;
            if is_job && until.is_some_and(|until| start - until > 12) {
                return Some(line);
            }
            until = Some(until.map_or(end, |until| until.max(end)));
        }
        None
    }

    /// Months of work, counting overlapping jobs once.
    pub(super) fn months_of_work(&self) -> i32 {
        let mut spans: Vec<(i32, i32)> = self
            .ranges
            .iter()
            .filter(|(line, range)| {
                self.section_of(*line) == Section::Experience && range.start <= range.end
            })
            .map(|(_, range)| (range.start, range.end))
            .collect();
        spans.sort_unstable();
        let mut total = 0;
        let mut until = i32::MIN;
        for (start, end) in spans {
            total += (end - start.max(until)).max(0);
            until = until.max(end);
        }
        let stated: i32 = self
            .durations
            .iter()
            .filter(|(line, _)| self.section_of(*line) == Section::Experience)
            .map(|(_, months)| months)
            .sum();
        total + stated
    }
}

enum Heading {
    Known(Section),
    Odd {
        kind: Section,
        meant: &'static str,
        spaced: bool,
    },
}

fn heading(line: &str, after_blank: bool) -> Option<Heading> {
    let text = line.trim();
    if text.is_empty() || text.starts_with("- ") || text.ends_with(['.', ',', ';']) {
        return None;
    }
    // "Skills: Python, SQL" is a heading with its content on the same line.
    if let Some((label, rest)) = text.split_once(':')
        && !rest.trim().is_empty()
    {
        return known_heading(label, false)
            .filter(|_| label.chars().count() <= 40)
            .map(Heading::Known);
    }
    let text = text.trim_end_matches(':').trim_end();
    if text.chars().count() > 60 || text.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let capitals = text
        .split_whitespace()
        .filter(|word| word.chars().count() > 3)
        .all(|word| word.starts_with(|c: char| !c.is_lowercase()));
    if let Some(section) = known_heading(text, capitals) {
        // A single everyday word in running text, such as "work", is not a heading.
        let plain = text.starts_with(char::is_lowercase) && !after_blank;
        return (!plain).then_some(Heading::Known(section));
    }
    if !capitals {
        return None;
    }
    spaced_heading(text).or_else(|| misspelled_heading(text))
}

/// "E D U C A T I O N"
fn spaced_heading(text: &str) -> Option<Heading> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    let letters = parts
        .iter()
        .filter(|part| part.chars().count() == 1)
        .count();
    if letters < 5 || letters * 10 < parts.len() * 9 {
        return None;
    }
    let joined = fold(&parts.concat());
    HEADINGS.iter().find_map(|&(kind, names)| {
        names.iter().find_map(|&name| {
            let plain = name.replace(' ', "");
            let same = joined == plain
                || joined.strip_suffix('s') == Some(&plain)
                || joined.replace("ies", "y") == plain;
            same.then_some(Heading::Odd {
                kind,
                meant: name,
                spaced: true,
            })
        })
    })
}

/// "Work Experiance"
fn misspelled_heading(text: &str) -> Option<Heading> {
    const WORTH_CHECKING: [(Section, &str); 21] = [
        (Section::Experience, "experience"),
        (Section::Experience, "work experience"),
        (Section::Experience, "professional experience"),
        (Section::Experience, "employment"),
        (Section::Experience, "employment history"),
        (Section::Education, "education"),
        (Section::Education, "qualifications"),
        (Section::Education, "education and training"),
        (Section::Certifications, "certifications"),
        (Section::Certifications, "certificates"),
        (Section::Skills, "technical skills"),
        (Section::Skills, "key skills"),
        (Section::Skills, "competencies"),
        (Section::Summary, "professional summary"),
        (Section::Summary, "personal statement"),
        (Section::Summary, "objective"),
        (Section::Volunteering, "volunteering"),
        (Section::Other, "references"),
        (Section::Other, "interests"),
        (Section::Other, "achievements"),
        (Section::Languages, "languages"),
    ];
    let written = fold(text);
    WORTH_CHECKING.into_iter().find_map(|(kind, meant)| {
        let allowed = if meant.len() >= 9 { 2 } else { 1 };
        let same_start = written.chars().next() == meant.chars().next();
        (same_start && distance(&written, meant) <= allowed).then_some(Heading::Odd {
            kind,
            meant,
            spaced: false,
        })
    })
}

/// Letters to add, remove, change, or swap to get from one word to the other.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > 2 {
        return usize::MAX;
    }
    let mut rows = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let changed = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = changed.min(rows[i - 1][j] + 1).min(rows[i][j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}

/// Counts small words of English, and small words of other languages.
pub(super) fn small_words(text: &str) -> (usize, usize) {
    const ENGLISH: &[&str] = &[
        "the", "and", "of", "to", "in", "for", "with", "on", "at", "from", "by", "as", "my", "i",
    ];
    const OTHER: &[&str] = &[
        "de", "la", "el", "los", "las", "y", "en", "con", "para", "del", "et", "les", "des", "du",
        "le", "un", "une", "pour", "avec", "und", "der", "die", "das", "mit", "fur", "von", "im",
        "e", "em", "com", "da", "do", "di", "il", "per", "het", "een", "van", "w", "na",
    ];
    let (mut english, mut other) = (0, 0);
    for token in tokens(text) {
        let word = fold(&text[token.start..token.end]);
        english += usize::from(ENGLISH.contains(&word.as_str()));
        other += usize::from(OTHER.contains(&word.as_str()));
    }
    (english, other)
}

fn is_english(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let latin = text
        .chars()
        .filter(|c| c.is_alphabetic() && u32::from(*c) < 0x250)
        .count();
    if latin * 2 < letters {
        return false;
    }
    let (english, other) = small_words(text);
    other < 8 || other <= english * 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(line: &str) -> Option<Section> {
        match heading(line, true) {
            Some(Heading::Known(kind) | Heading::Odd { kind, .. }) => Some(kind),
            None => None,
        }
    }

    #[test]
    fn knows_headings_from_many_professions() {
        for (line, kind) in [
            ("EXPERIENCE", Section::Experience),
            ("Work History:", Section::Experience),
            ("Clinical Experience", Section::Experience),
            ("Teaching Experience", Section::Experience),
            ("Licences & Certifications", Section::Certifications),
            ("Registration and Training", Section::Certifications),
            ("Education and Qualifications", Section::Education),
            ("Skills and Interests", Section::Skills),
            ("Skills: welding, soldering", Section::Skills),
            ("Core Competencies", Section::Skills),
            ("Hobbies", Section::Other),
            ("Awards & Honours", Section::Other),
            ("Voluntary Work", Section::Volunteering),
            ("E X P E R I E N C E", Section::Experience),
            ("Work Experiance", Section::Experience),
            ("Eduction", Section::Education),
        ] {
            assert_eq!(kind_of(line), Some(kind), "{line}");
        }
    }

    #[test]
    fn running_text_is_not_a_heading() {
        for line in [
            "I have experience.",
            "- Skills",
            "Five years of work in hotels and restaurants",
            "Experience 2019",
            "Head Chef",
            "University of Wharfedale",
            "Harbourside Primary School",
            "Staff Nurse, Surgical Ward",
            "Excellence",
            "J. Hallam and Sons",
        ] {
            assert_eq!(kind_of(line), None, "{line}");
        }
    }

    #[test]
    fn distance_counts_swaps_once() {
        assert_eq!(distance("experiecne", "experience"), 1);
        assert_eq!(distance("education", "education"), 0);
        assert_eq!(distance("a", "education"), usize::MAX);
    }

    #[test]
    fn tells_english_from_other_languages() {
        assert!(is_english(
            "Led a team of four in the kitchen and cooked for guests"
        ));
        assert!(is_english("Python, SQL, Excel"));
        assert!(!is_english(
            "Responsable de la cocina y de los pedidos en el hotel, con un equipo de cinco para el servicio del restaurante"
        ));
        assert!(!is_english("看護師として六年間勤務"));
    }

    #[test]
    fn counts_work_by_dates_and_by_duration_once() {
        let months = |jobs: &str| {
            let cv = crate::from_text(&format!("Ana Ruiz\n\nExperience\n{jobs}\n\nEducation\nSchool, 1990 - 2000\n\nVolunteering\nFair helper (9 years)")).unwrap();
            Document::new(&cv, 2026).months_of_work()
        };
        assert_eq!(months("Cook, January 2019 - January 2020"), 12);
        assert_eq!(
            months("Cook, January 2019 - January 2020\nBaker, July 2019 - July 2020"),
            18
        );
        assert_eq!(
            months("Cook, January 2019 - January 2020\nBaker (2 years)"),
            36
        );
        assert_eq!(months("- Cooked for 3 years"), 0);
    }

    #[test]
    fn a_gap_is_a_full_year() {
        let gap = |end: &str| {
            let cv = crate::from_text(&format!(
                "Ana Ruiz\n\nExperience\nCook, March 2021 - May 2022\nBaker, January 2018 - {end}"
            ))
            .unwrap();
            Document::new(&cv, 2026).gap()
        };
        assert_eq!(gap("March 2020"), None);
        assert_eq!(gap("February 2020"), Some(3));
    }
}
