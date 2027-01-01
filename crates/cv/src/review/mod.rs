//! Checking a CV. Everything here is fixed rules, so the same CV always scores the same.

mod checks;
mod dates;
mod document;
mod job;
mod patterns;
mod posting;
mod posting_words;
mod spelling;

use crate::model::{
    CvConfidence, CvFinding, CvGroup, CvGroupScore, CvKeyword, CvPlace, CvReview, CvText,
};
pub use checks::{Check, Evidence, checks};
use document::Document;
pub(crate) use posting_words::FIELDS;

const NOTE: &str = "This score is JobHelm's own guide. It shows how clear and easy to read your CV is, not how good you are at your job. Employers use different systems and people, so no score can promise an interview.";

/// Checks a CV, and compares it with a job text when one is given.
///
/// The score only concerns the CV itself. A job text adds [`CvReview::job`] and may add a
/// finding, but never changes the score.
///
/// `this_year` is the year "present" stands for. The caller gives it, so that the same CV in
/// the same year always gets the same review.
///
/// `accepted_words` are words the person has said are right. Their word is final: the `spelling`
/// and `check_words` findings leave them out, whatever their capitals and accents. No other
/// check looks at them.
#[must_use]
pub fn review(
    cv: &CvText,
    job_description: Option<&str>,
    this_year: i16,
    accepted_words: &[String],
) -> CvReview {
    let document = Document::new(cv, i32::from(this_year));
    let mut found = checks::run(&document, accepted_words);
    let job = job_description
        .filter(|text| !text.trim().is_empty())
        .map(|text| {
            let (comparison, finding) = job::compare(&document, text);
            found.extend(finding);
            comparison
        });
    let (groups, findings) = score(found);
    let terms = |wanted: &dyn Fn(&CvKeyword) -> bool| -> Vec<String> {
        job.iter()
            .flat_map(|job| &job.keywords)
            .filter(|keyword| wanted(keyword))
            .map(|keyword| keyword.term.clone())
            .collect()
    };
    let is_clear = |keyword: &CvKeyword| keyword.confidence == CvConfidence::Clear;
    let matched = terms(&|keyword| keyword.in_cv);
    let missing = terms(&|keyword| !keyword.in_cv && is_clear(keyword));
    let possible = terms(&|keyword| !keyword.in_cv && !is_clear(keyword));
    CvReview {
        score: groups.iter().map(|group| group.earned).sum(),
        groups,
        findings,
        matched,
        missing,
        possible,
        job,
        note: NOTE.to_owned(),
    }
}

/// Takes each finding's points from its group. A group never goes below zero, and a finding
/// reports the points it really cost, so 100 less all the points is the score.
fn score(found: Vec<checks::Found>) -> (Vec<CvGroupScore>, Vec<CvFinding>) {
    let mut findings: Vec<CvFinding> = found
        .into_iter()
        .map(|found| CvFinding {
            code: found.check.code.to_owned(),
            group: found.check.group,
            severity: found.check.severity,
            message: found.message,
            fix: found.fix,
            location: location(&found.places),
            places: found.places,
            words: found.words,
            points: found.points,
        })
        .collect();
    findings.sort_by_key(|finding| (finding.severity, std::cmp::Reverse(finding.points)));
    let groups = CvGroup::ALL
        .into_iter()
        .map(|group| {
            let mut left = group.points();
            for finding in findings.iter_mut().filter(|finding| finding.group == group) {
                finding.points = finding.points.min(left);
                left -= finding.points;
            }
            CvGroupScore {
                group,
                label: group.label().to_owned(),
                earned: left,
                possible: group.points(),
            }
        })
        .collect();
    (groups, findings)
}

/// The first place in words, and how many more there are.
fn location(places: &[CvPlace]) -> String {
    let Some(first) = places.first() else {
        return String::new();
    };
    let section = if first.section.is_empty() {
        String::new()
    } else {
        format!(" in {}", first.section)
    };
    let more = match places.len() - 1 {
        0 => String::new(),
        1 => ", and 1 more place".to_owned(),
        count => format!(", and {count} more places"),
    };
    format!("Line {}{section}: {}{more}", first.line, first.excerpt)
}
