//! Advice on a CV, checked against the CV itself.

use crate::AiError;
use crate::facts::{FactWarning, check_facts};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

const MAX_EDITS: usize = 30;
const MAX_GAPS: usize = 30;

/// Suggestions for a CV. Nothing in the CV changes until the user decides.
#[derive(Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvAdvice {
    /// How well the CV fits the job, and what to change first.
    pub summary: String,
    /// Changes to make, most useful first.
    pub edits: Vec<CvEdit>,
    /// What the job asks for and the CV does not show.
    pub gaps: Vec<String>,
    /// Suggestions left out because they were not about text in the CV, or changed nothing.
    pub left_out: u32,
}

/// One change to a CV.
#[derive(Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CvEdit {
    /// The text to replace, exactly as the CV has it. Edits never overlap.
    pub original: String,
    /// The text to put in its place.
    pub suggested: String,
    /// Why it is better.
    pub reason: String,
    /// Facts in the suggestion that the CV does not have.
    pub warnings: Vec<FactWarning>,
}

// Both hold text from a CV, and `{:?}` ends up in logs.
impl std::fmt::Debug for CvAdvice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CvAdvice")
            .field("edits", &self.edits.len())
            .field("gaps", &self.gaps.len())
            .field("left_out", &self.left_out)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for CvEdit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CvEdit")
            .field("warnings", &self.warnings.len())
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct RawAdvice {
    summary: String,
    edits: Vec<RawEdit>,
    gaps: Vec<String>,
}

#[derive(Deserialize)]
struct RawEdit {
    original: String,
    suggested: String,
    #[serde(default)]
    reason: String,
}

/// Reads a model's reply, and keeps only the edits that hold up.
pub(crate) fn read(reply: &str, cv: &str) -> Result<CvAdvice, AiError> {
    let raw: RawAdvice = serde_json::from_str(json_in(reply)).map_err(|_| AiError::BadReply)?;
    let text = Searchable::new(cv);
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut edits = Vec::new();
    let mut left_out = 0_u32;
    for edit in raw.edits {
        let suggested = without_bullet(edit.suggested.trim());
        let place = text
            .find(without_bullet(edit.original.trim()))
            .filter(|(start, end)| {
                let overlaps = taken.iter().any(|(from, to)| start < to && from < end);
                !overlaps && !suggested.is_empty() && cv[*start..*end] != *suggested
            });
        let Some((start, end)) = place.filter(|_| edits.len() < MAX_EDITS) else {
            left_out = left_out.saturating_add(1);
            continue;
        };
        taken.push((start, end));
        edits.push(CvEdit {
            original: cv[start..end].to_owned(),
            suggested: suggested.to_owned(),
            reason: edit.reason.trim().to_owned(),
            warnings: check_facts(suggested, &[cv]),
        });
    }
    let gaps = raw
        .gaps
        .iter()
        .map(|gap| gap.trim().to_owned())
        .filter(|gap| !gap.is_empty())
        .take(MAX_GAPS)
        .collect();
    Ok(CvAdvice {
        summary: raw.summary.trim().to_owned(),
        edits,
        gaps,
        left_out,
    })
}

/// The JSON object in a reply. Small models put it in a code block or add a sentence.
fn json_in(reply: &str) -> &str {
    match (reply.find('{'), reply.rfind('}')) {
        (Some(start), Some(end)) if start < end => &reply[start..=end],
        _ => reply,
    }
}

fn without_bullet(text: &str) -> &str {
    ["- ", "* ", "\u{2022} "]
        .iter()
        .find_map(|bullet| text.strip_prefix(bullet))
        .unwrap_or(text)
        .trim_start()
}

/// A text in which spaces, line breaks, and kinds of quote and dash do not matter.
struct Searchable {
    plain: String,
    /// For each byte of `plain`, where its character starts and ends in the text.
    places: Vec<(usize, usize)>,
}

impl Searchable {
    fn new(text: &str) -> Self {
        let mut plain = String::with_capacity(text.len());
        let mut places = Vec::with_capacity(text.len());
        for (start, c) in text.char_indices() {
            let c = match c {
                '\u{2018}' | '\u{2019}' => '\'',
                '\u{201c}' | '\u{201d}' => '"',
                '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
                c if c.is_whitespace() => ' ',
                c => c,
            };
            if c == ' ' && plain.ends_with(' ') {
                continue;
            }
            plain.push(c);
            places.resize(
                plain.len(),
                (
                    start,
                    start + text[start..].chars().next().map_or(0, char::len_utf8),
                ),
            );
        }
        Self { plain, places }
    }

    /// Where the words of `part` are, as whole words.
    fn find(&self, part: &str) -> Option<(usize, usize)> {
        let part = Self::new(part.trim()).plain;
        if part.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            return None;
        }
        self.plain
            .match_indices(&part)
            .map(|(at, _)| (at, at + part.len()))
            .find(|&(start, end)| {
                let inside = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
                let cut_start =
                    inside(self.plain[..start].chars().next_back()) && inside(part.chars().next());
                let cut_end =
                    inside(self.plain[end..].chars().next()) && inside(part.chars().next_back());
                !cut_start && !cut_end
            })
            .map(|(start, end)| (self.places[start].0, self.places[end - 1].1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::FactKind;
    use serde_json::json;

    const CV: &str = "Ana Ruiz\n\nExperience\n- Responsible for the\n  kitchen\u{2019}s orders\n- Cooked lunch for 80 guests";

    fn advice(edits: &[(&str, &str)]) -> CvAdvice {
        let edits: Vec<_> = edits
            .iter()
            .map(|(original, suggested)| json!({ "original": original, "suggested": suggested, "reason": "Clearer." }))
            .collect();
        let reply = json!({ "summary": " Good fit. ", "edits": edits, "gaps": ["Pastry", " "] });
        read(&reply.to_string(), CV).unwrap()
    }

    #[test]
    fn keeps_edits_about_real_text_and_returns_that_text() {
        let advice = advice(&[
            (
                "- Responsible for the kitchen's orders",
                "- Ordered the kitchen's food",
            ),
            (
                "Cooked lunch for 80 guests",
                "Cooked lunch for 80 guests a day",
            ),
        ]);
        assert_eq!(advice.summary, "Good fit.");
        assert_eq!(advice.gaps, ["Pastry"]);
        assert_eq!((advice.edits.len(), advice.left_out), (2, 0));
        for edit in &advice.edits {
            assert!(CV.contains(&edit.original));
            assert_eq!(edit.warnings, []);
        }
        assert_eq!(
            advice.edits[0].original,
            "Responsible for the\n  kitchen\u{2019}s orders"
        );
        assert_eq!(advice.edits[0].suggested, "Ordered the kitchen's food");
    }

    #[test]
    fn drops_edits_that_are_not_about_the_cv() {
        let advice = advice(&[
            ("Managed a team of ten", "Led ten cooks"),
            ("Cooked lunch for 80 guests", "Cooked lunch for 80 guests"),
            ("lunch for 80", "dinner for 80"),
            ("for 80 guests", "for eighty guests"),
            ("ooked", "x"),
            ("", "Added text"),
            ("Ana Ruiz", " "),
        ]);
        let kept: Vec<&str> = advice
            .edits
            .iter()
            .map(|edit| edit.original.as_str())
            .collect();
        assert_eq!(kept, ["lunch for 80"]);
        assert_eq!(advice.left_out, 6);
    }

    #[test]
    fn warns_about_facts_the_cv_does_not_have() {
        let advice = advice(&[(
            "Cooked lunch for 80 guests",
            "Cooked lunch for 120 guests at Hotel Mira",
        )]);
        let kinds: Vec<FactKind> = advice.edits[0]
            .warnings
            .iter()
            .map(|warning| warning.kind)
            .collect();
        assert_eq!(kinds, [FactKind::Number, FactKind::Name]);
    }

    #[test]
    fn reads_json_inside_other_text_and_refuses_the_rest() {
        let wrapped = "Here you are:\n```json\n{\"summary\":\"s\",\"edits\":[],\"gaps\":[]}\n```";
        assert_eq!(read(wrapped, CV).unwrap().summary, "s");
        for reply in [
            "",
            "no json",
            "{}",
            "}{",
            "{\"summary\":1,\"edits\":[],\"gaps\":[]}",
            "[1]",
        ] {
            assert_eq!(read(reply, CV), Err(AiError::BadReply), "{reply}");
        }
    }

    #[test]
    fn debug_output_holds_no_cv_text() {
        let advice = advice(&[("Cooked lunch for 80 guests", "Cooked for 80 guests")]);
        let shown = format!("{advice:?} {:?}", advice.edits);
        assert!(!shown.contains("guests"), "{shown}");
    }
}
