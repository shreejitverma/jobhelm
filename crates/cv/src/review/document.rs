//! The shape of a CV: lines, headings, sections, and points.

use crate::dictionary::{is_common, is_listed};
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
            "competence",
            "core competence",
            "key competence",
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
    // "Clinical Experience" and "Laboratory Skills" are headings. "Department of Education",
    // "Head of Training", and "Pearson Education" are employers and jobs, so every word before
    // the last has to be one that describes a section.
    let (last, before) = words.split_last()?;
    if !looks_like_heading || words.len() > 5 || text.contains(',') {
        return None;
    }
    let describes = |list: &[&str]| before.iter().all(|word| list.contains(&word.as_str()));
    match last.as_str() {
        "experience" | "employment" if describes(WORK_KINDS) => Some(Section::Experience),
        "skill" | "competency" | "competence" | "proficiency" if describes(WORK_KINDS) => {
            Some(Section::Skills)
        }
        "project" if describes(WORK_KINDS) => Some(Section::Projects),
        "publication" if describes(WORK_KINDS) => Some(Section::Publications),
        "volunteering" if describes(WORK_KINDS) => Some(Section::Volunteering),
        "education" | "qualification" if describes(STUDY_KINDS) => Some(Section::Education),
        "certification" | "certificate" | "licence" | "license" | "training" | "registration"
        | "membership"
            if describes(STUDY_KINDS) =>
        {
            Some(Section::Certifications)
        }
        _ => None,
    }
}

/// Words before "experience", "skills", or "projects" in a heading.
const WORK_KINDS: &[&str] = &[
    "academic",
    "additional",
    "administrative",
    "and",
    "business",
    "childcare",
    "clinical",
    "commercial",
    "computer",
    "construction",
    "core",
    "creative",
    "culinary",
    "customer",
    "design",
    "digital",
    "driving",
    "early",
    "editorial",
    "engineering",
    "farming",
    "finance",
    "financial",
    "freelance",
    "hospitality",
    "industry",
    "interpersonal",
    "key",
    "laboratory",
    "language",
    "leadership",
    "legal",
    "management",
    "manufacturing",
    "marketing",
    "media",
    "medical",
    "military",
    "nursing",
    "office",
    "organisational",
    "organizational",
    "other",
    "paid",
    "people",
    "personal",
    "practical",
    "previous",
    "professional",
    "programming",
    "recent",
    "related",
    "relevant",
    "research",
    "retail",
    "sale",
    "scientific",
    "selected",
    "service",
    "software",
    "special",
    "specialist",
    "student",
    "supervisory",
    "teaching",
    "technical",
    "trade",
    "unpaid",
    "volunteer",
    "voluntary",
    "warehouse",
    "work",
    "writing",
];

/// Words before "education", "training", or "certificates" in a heading.
const STUDY_KINDS: &[&str] = &[
    "academic",
    "additional",
    "and",
    "clinical",
    "continuing",
    "current",
    "formal",
    "further",
    "higher",
    "industry",
    "key",
    "medical",
    "other",
    "professional",
    "recent",
    "relevant",
    "safety",
    "specialist",
    "teaching",
    "technical",
    "trade",
    "vocational",
    "work",
];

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
    /// The last month of this year, counted like those of [`DateRange`].
    this_december: i32,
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
            this_december: this_year * 12 + 11,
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
        let mut current = 0;
        for (index, text) in self.cv.text.lines().enumerate() {
            let heading = if index == 0 {
                None
            } else {
                heading(text, after_blank)
            };
            let is_heading = heading.is_some();
            let in_work = self.sections[current].kind.shows_work();
            let mut section = current;
            match heading {
                Some(Heading::Known(kind)) => {
                    section = self.start_section(kind, text);
                    current = section;
                }
                Some(Heading::Inline(kind)) => {
                    section = self.start_section(kind, text);
                    // "Tools: saw, lathe" inside a job is about that job, and more jobs follow.
                    // Study after an empty line is a part of its own.
                    let own_part = after_blank
                        && matches!(
                            kind,
                            Section::Education | Section::Certifications | Section::Experience
                        );
                    if !in_work || own_part {
                        current = section;
                    }
                }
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
                    section = self.start_section(kind, text);
                    current = section;
                }
                None => {}
            }
            after_blank = text.trim().is_empty();
            self.lines.push(Line {
                number: u32::try_from(index + 1).unwrap_or(u32::MAX),
                text,
                section,
                heading: is_heading,
            });
        }
    }

    /// Adds a section, and returns its index.
    fn start_section(&mut self, kind: Section, text: &str) -> usize {
        let title = text.split_once(':').map_or(text, |(title, _)| title);
        self.sections.push(SectionInfo {
            kind,
            title: excerpt(title.trim_start_matches("- "), 60),
        });
        self.sections.len() - 1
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

    /// True when a line has a date that is still to come, or goes on until now.
    pub(super) fn is_unfinished(&self, line: usize) -> bool {
        let first = self.ranges.partition_point(|(ranged, _)| *ranged < line);
        let mut ranges = self.ranges[first..]
            .iter()
            .take_while(|(ranged, _)| *ranged == line);
        let goes_on = |range: &DateRange| {
            range.end > self.this_december
                || range.end == self.this_december && range.styles.1.is_none()
        };
        ranges.any(|(_, range)| goes_on(range))
            || dates::find(self.lines[line].text)
                .iter()
                .any(|date| date.first_month > self.this_december)
    }

    /// True when a paragraph or a job starts on a line, and no bullet point.
    pub(super) fn starts_text(&self, line: usize) -> bool {
        let item = self.items.binary_search_by_key(&line, |item| item.line);
        item.is_ok_and(|item| !self.items[item].bullet)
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

    /// The line of a job that starts a year or more after an earlier job, and everything else
    /// before it, had ended.
    /// Study, volunteering, and a break that is written down all fill the time between.
    pub(super) fn gap(&self) -> Option<usize> {
        let mut spans: Vec<(i32, i32, Option<usize>)> = self
            .ranges
            .iter()
            .filter(|(_, range)| range.start <= range.end)
            .map(|(line, range)| (range.start, range.end, Some(*line)))
            .collect();
        // "Temp chef, 2013" says that the person did something that year, and "Served 2000
        // guests" is no job, so a single number only fills time.
        let has_range = |line: usize| self.ranges.iter().any(|(ranged, _)| *ranged == line);
        for (index, line) in self.lines.iter().enumerate() {
            if !has_range(index) {
                let dates = dates::find(line.text).into_iter();
                spans.extend(dates.map(|date| (date.first_month, date.last_month, None)));
            }
        }
        spans.sort_unstable();
        let mut until: Option<i32> = None;
        let mut had_job = false;
        for (start, end, line) in spans {
            let job = line.filter(|line| self.section_of(*line) == Section::Experience);
            if job.is_some() && had_job && until.is_some_and(|until| start - until > 12) {
                return job;
            }
            had_job |= job.is_some();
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
            // The last month counts too: January to December is a year.
            .map(|(_, range)| (range.start, range.end + 1))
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
    /// With its content on the same line.
    Inline(Section),
    Odd {
        kind: Section,
        meant: &'static str,
        spaced: bool,
    },
}

fn heading(line: &str, after_blank: bool) -> Option<Heading> {
    let text = line.trim();
    if text.is_empty() || text.ends_with(['.', ',', ';']) {
        return None;
    }
    // An icon before a heading reads as a bullet: "- EXPERIENCE".
    if let Some(text) = text.strip_prefix("- ") {
        let shouts = text.contains(char::is_uppercase) && !text.contains(char::is_lowercase);
        let starts_big = text.starts_with(char::is_uppercase);
        return known_heading(text, false)
            .filter(|_| shouts || (after_blank && starts_big))
            .filter(|_| !text.contains(':'))
            .map(Heading::Known);
    }
    // "Skills: Python, SQL" is a heading with its content on the same line.
    if let Some((label, rest)) = text.split_once(':')
        && !rest.trim().is_empty()
    {
        return known_heading(label, false)
            .filter(|_| label.chars().count() <= 40)
            .map(Heading::Inline);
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
    // "Educational" is a word of its own.
    if tokens(text)
        .iter()
        .all(|token| is_common(&fold(&text[token.start..token.end])))
    {
        return None;
    }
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

/// Most of the longer words of an English CV are English words. In a CV in Swedish, Turkish, or
/// Indonesian, few are, and small words alone do not show it.
fn is_english(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let latin = text
        .chars()
        .filter(|c| c.is_alphabetic() && u32::from(*c) < 0x250)
        .count();
    if latin * 2 < letters {
        return false;
    }
    // Names have capitals, so they do not count against the text.
    let (mut long, mut known) = (0, 0);
    for token in tokens(text) {
        let word = &text[token.start..token.end];
        if word.chars().count() >= 5 && word.chars().all(char::is_lowercase) {
            long += 1;
            known += usize::from(is_listed(&fold(word)));
        }
    }
    if long >= 10 && known * 100 < long * ENGLISH_SHARE {
        return false;
    }
    let (english, other) = small_words(text);
    other < 8 || other <= english * 2
}

/// Of the longer words, in percent. The English samples have 93 or more, one full of slips has
/// 75, and samples in 15 other languages have under 10.
const ENGLISH_SHARE: usize = 50;

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(line: &str) -> Option<Section> {
        match heading(line, true) {
            Some(Heading::Known(kind) | Heading::Inline(kind) | Heading::Odd { kind, .. }) => {
                Some(kind)
            }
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
            ("Educaton", Section::Education),
            ("Eduction", Section::Education),
            ("Competences", Section::Skills),
            ("Core Competences", Section::Skills),
            ("- EXPERIENCE", Section::Experience),
            ("- Education", Section::Education),
            ("Relevant Work Experience", Section::Experience),
            ("Laboratory Skills", Section::Skills),
            ("Professional Training", Section::Certifications),
            ("Further Education", Section::Education),
            ("Software Projects", Section::Projects),
            ("Selected Research Publications", Section::Publications),
            ("Student Volunteering", Section::Volunteering),
            ("Other Relevant Work Experience", Section::Experience),
            ("Other Recent Relevant Work Experience", Section::Experience),
        ] {
            assert_eq!(kind_of(line), Some(kind), "{line}");
        }
    }

    #[test]
    fn running_text_is_not_a_heading() {
        for line in [
            "I have experience.",
            "- Skills: cooking",
            "- skills",
            "Department of Education",
            "Ministry of Education",
            "Head of Training",
            "Director of Education",
            "Pearson Education",
            "Apex Training",
            "Babcock Training",
            "Prison Education",
            "City Employment",
            "Training, Ward 4",
            "Certificate of Registration",
            "Board of Education",
            "Educational",
            "Experienced",
            "Center for Research Publications",
            "Acme Experience",
            "Acme Skills",
            "Acme Projects",
            "Acme Publications",
            "Acme Volunteering",
            "Technical skills in my work",
            "Recent and Other Relevant Work Experience",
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
        assert_eq!(months("Cook, January 2015 - December 2019"), 60);
        assert_eq!(months("Cook, January 2019 - January 2020"), 13);
        assert_eq!(
            months("Cook, January 2019 - June 2019\nBaker, July 2019 - December 2019"),
            12
        );
        assert_eq!(
            months("Cook, January 2019 - January 2020\nBaker, July 2019 - July 2020"),
            19
        );
        assert_eq!(
            months("Cook, January 2019 - January 2020\nBaker (2 years)"),
            37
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

    #[test]
    fn a_gap_is_between_two_jobs() {
        let gap = |text: &str| {
            let cv = crate::from_text(&format!("Ana Ruiz\n\n{text}")).unwrap();
            Document::new(&cv, 2026).gap()
        };
        let study = "Education\nBSc Biology, 2010 - 2014";
        let job = "Experience\nBaker, 2018 - 2020";
        assert_eq!(gap(&format!("{job}\n\n{study}")), None);
        assert_eq!(
            gap(&format!("{job}\nCook, 2008 - 2010\n\n{study}")),
            Some(3)
        );
        let chef = "Experience\nCook, 2010 - 2012\nTemp chef, 2013\nBaker, 2014 - 2020";
        assert_eq!(gap(chef), None);
        assert!(gap(&chef.replace("Temp chef, 2013\n", "")).is_some());
        for point in [
            "Served 2000 guests a week",
            "Ran 40 servers on Windows Server 2008",
        ] {
            let one = format!("Experience\nCook, Blue Door, 2019 - 2021\n- {point}");
            assert_eq!(gap(&one), None, "{point}");
        }
    }

    #[test]
    fn a_label_inside_a_job_does_not_end_the_jobs() {
        let read = |text: &str| -> Vec<Section> {
            let cv = crate::from_text(text).unwrap();
            let document = Document::new(&cv, 2026);
            (0..document.lines.len())
                .map(|line| document.section_of(line))
                .collect()
        };
        let jobs =
            "Ana Ruiz\nExperience\nDeveloper, Acme\nTechnologies: Go, Kafka\nTester, Beta\n- Led\n";
        assert_eq!(
            read(jobs),
            [
                Section::Top,
                Section::Experience,
                Section::Experience,
                Section::Skills,
                Section::Experience,
                Section::Experience
            ]
        );
        // Outside a job, and for study after an empty line, the label starts a part.
        assert_eq!(
            read("Ana Ruiz\nSkills: Go\nKafka"),
            [Section::Top, Section::Skills, Section::Skills]
        );
        assert_eq!(
            read("Ana Ruiz\nExperience\nCook\n\nEducation: BSc\nLeeds")[4..],
            [Section::Education, Section::Education]
        );
    }

    /// The share of longer words that are English, in percent.
    fn english_share(text: &str) -> usize {
        let words: Vec<String> = tokens(text)
            .iter()
            .map(|token| text[token.start..token.end].to_owned())
            .filter(|word| word.chars().count() >= 5 && word.chars().all(char::is_lowercase))
            .collect();
        words.iter().filter(|word| is_listed(&fold(word))).count() * 100 / words.len()
    }

    #[test]
    fn many_languages_are_not_taken_for_english() {
        for (language, text) in [
            (
                "Swedish",
                "Ansvarade för patienter i akuta situationer och samarbetade med läkare i teamet. Ledde introduktion av nya kollegor och utvecklade rutiner som minskade väntetider i mottagningen. Arbetade med dokumentation, planering och uppföljning.",
            ),
            (
                "Finnish",
                "Vastasin potilaiden hoidosta osastolla ja ohjasin uusia työntekijöitä. Kehitin toimintatapoja, jotka lyhensivät odotusaikoja. Työskentelin yhteistyössä lääkäreiden kanssa ja kirjasin hoitotiedot järjestelmään.",
            ),
            (
                "Czech",
                "Pečoval jsem o pacienty na oddělení a školil nové kolegy. Vytvořil jsem postupy, které zkrátily čekací dobu. Spolupracoval jsem s lékaři a vedl dokumentaci v nemocničním systému každý den.",
            ),
            (
                "Turkish",
                "Hastaların bakımından sorumlu oldum ve yeni çalışanları eğittim. Bekleme süresini azaltan yöntemler geliştirdim. Doktorlarla birlikte çalıştım ve kayıtları hastane sisteminde düzenli olarak tuttum.",
            ),
            (
                "Indonesian",
                "Bertanggung jawab atas perawatan pasien di bangsal dan melatih karyawan baru. Mengembangkan prosedur yang mengurangi waktu tunggu. Bekerja sama dengan dokter dan mencatat data pasien setiap hari.",
            ),
            (
                "Danish",
                "Havde ansvar for patienter i akutte situationer og samarbejdede med læger i teamet. Oplærte nye kolleger og udviklede rutiner, som forkortede ventetiden. Arbejdede med dokumentation og planlægning.",
            ),
            (
                "Norwegian",
                "Hadde ansvar for pasienter i akutte situasjoner og samarbeidet med leger i teamet. Lærte opp nye kolleger og utviklet rutiner som kortet ned ventetiden. Arbeidet med dokumentasjon og planlegging.",
            ),
            (
                "Polish",
                "Opiekowałem się pacjentami na oddziale i szkoliłem nowych pracowników. Opracowałem procedury, które skróciły czas oczekiwania. Współpracowałem z lekarzami i prowadziłem dokumentację medyczną.",
            ),
            (
                "Hungarian",
                "Betegek ellátásáért feleltem az osztályon, és új munkatársakat tanítottam be. Olyan eljárásokat dolgoztam ki, amelyek csökkentették a várakozási időt. Orvosokkal dolgoztam együtt minden nap.",
            ),
            (
                "Romanian",
                "Am răspuns de îngrijirea pacienților din secție și am instruit colegii noi. Am creat proceduri care au redus timpul de așteptare. Am lucrat împreună cu medicii și am ținut evidența zilnică.",
            ),
            (
                "Malay",
                "Bertanggungjawab terhadap penjagaan pesakit di wad dan melatih pekerja baharu. Membangunkan prosedur yang mengurangkan masa menunggu. Bekerjasama dengan doktor dan merekodkan data setiap hari.",
            ),
            (
                "Swahili",
                "Niliwajibika kwa huduma ya wagonjwa wodini na kuwafundisha wafanyakazi wapya. Nilianzisha taratibu zilizopunguza muda wa kusubiri. Nilifanya kazi pamoja na madaktari na kuandika kumbukumbu kila siku.",
            ),
            (
                "Croatian",
                "Brinuo sam o pacijentima na odjelu i obučavao nove kolege. Razvio sam postupke koji su skratili vrijeme čekanja. Surađivao sam s liječnicima i vodio dokumentaciju u bolničkom sustavu.",
            ),
            (
                "Dutch",
                "Verantwoordelijk voor patiënten op de afdeling en het inwerken van nieuwe collega's. Ontwikkelde werkwijzen die de wachttijd verkortten. Werkte samen met artsen en hield dossiers bij.",
            ),
            (
                "German",
                "Verantwortlich für Patienten auf der Station und die Einarbeitung neuer Kollegen. Entwickelte Abläufe, welche die Wartezeit verkürzten. Arbeitete täglich gemeinsam mit Ärzten und führte sorgfältig die Dokumentation.",
            ),
        ] {
            assert!(!is_english(text), "{language}: {}", english_share(text));
            assert!(
                english_share(text) < 50,
                "{language}: {}",
                english_share(text)
            );
        }
    }

    #[test]
    fn english_with_many_slips_or_terms_is_still_english() {
        for text in [
            "Responsable for patiants in the ward and trainned new colleages every month. Developped rutines that reduced waiting times for all patients. Worked closely with doctors and wrote the daily records for each person.",
            "Built services with kubernetes, kafka, postgres, terraform and grafana. Moved pipelines from jenkins to github actions and wrote helm charts for every team that needed them, which made releases faster.",
        ] {
            assert!(is_english(text), "{}", english_share(text));
        }
    }

    #[test]
    fn a_bullet_is_a_heading_only_when_it_stands_out() {
        for (line, after_blank, is_heading) in [
            ("- EXPERIENCE", false, true),
            ("- EXPERIENCE", true, true),
            ("- Experience", true, true),
            ("- Experience", false, false),
            ("- experience", true, false),
            ("- SKILLS: PYTHON", true, false),
            ("- 123", true, false),
        ] {
            assert_eq!(
                heading(line, after_blank).is_some(),
                is_heading,
                "{line} {after_blank}"
            );
        }
    }

    #[test]
    fn inline_skills_after_an_empty_line_still_leave_the_jobs_open() {
        let cv = crate::from_text("Ana Ruiz\nExperience\nCook\n\nTools: knives\nBaker").unwrap();
        let document = Document::new(&cv, 2026);
        assert_eq!(document.section_of(5), Section::Experience);
    }

    #[test]
    fn a_few_words_are_not_enough_to_judge_a_language() {
        // Nine unknown longer words could be anything, and ten could not.
        assert!(is_english(&"zzzzz ".repeat(9)));
        // Names and short words do not count.
        assert!(is_english(&"Zzzzz zz ".repeat(20)));
        assert!(!is_english(&"zzzzz ".repeat(10)));
        assert!(is_english(&format!(
            "{}{}",
            "zzzzz ".repeat(10),
            "kitchen ".repeat(10)
        )));
        assert!(!is_english(&format!(
            "{}{}",
            "zzzzz ".repeat(11),
            "kitchen ".repeat(10)
        )));
    }
}
