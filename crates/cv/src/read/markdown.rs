//! Markdown to plain text, for the marks people use in a CV.

use crate::model::CvLayout;
use crate::words::without_closing_marks;

/// Removes the marks and keeps the words. Headings become lines of their own.
pub(super) fn to_text(source: &str) -> (String, CvLayout) {
    let mut layout = CvLayout::default();
    let mut out = String::with_capacity(source.len());
    let mut in_table = false;
    for raw in source.lines() {
        let line = raw.trim();
        if line.starts_with('|') && line.matches('|').count() > 2 {
            layout.tables += u32::from(!in_table);
            in_table = true;
            if line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
                continue;
            }
            let cells: Vec<String> = line
                .trim_matches('|')
                .split('|')
                .map(|cell| inline(cell.trim()))
                .collect();
            let row = cells.join("  ");
            layout.table_characters = layout
                .table_characters
                .saturating_add(u32::try_from(row.chars().count()).unwrap_or(u32::MAX));
            out.push_str(&row);
            out.push('\n');
            continue;
        }
        in_table = false;
        let marks = line.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&marks) && line[marks..].starts_with(' ') {
            out.push('\n');
            out.push_str(&inline(without_closing_marks(line[marks..].trim())));
        } else if is_rule(line) {
            // A rule, or the underline of a heading.
        } else {
            out.push_str(&inline(without_quote_marks(line)));
        }
        out.push('\n');
    }
    (out, layout)
}

fn is_rule(line: &str) -> bool {
    let marks = line.chars().filter(|c| *c != ' ').count();
    marks >= 3
        && ['-', '*', '_', '=']
            .iter()
            .any(|&mark| line.chars().all(|c| c == mark || c == ' '))
}

/// A quoted line without its `>` marks. ">90% of guests came back" is no quotation.
fn without_quote_marks(line: &str) -> &str {
    let rest = line.trim_start_matches(['>', ' ']);
    let marks = &line[..line.len() - rest.len()];
    if rest.is_empty() || marks.ends_with(' ') {
        rest
    } else {
        line
    }
}

/// Removes emphasis and code marks, and turns `[text](url)` into `text (url)`.
fn inline(text: &str) -> String {
    let (bullet, text) = match text.strip_prefix("* ") {
        Some(rest) => ("- ", rest),
        None => ("", text),
    };
    let mut out = Marked::default();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some((label, url, after)) = link(&rest[open..]) else {
            out.push_source(&rest[..=open]);
            rest = &rest[open + 1..];
            continue;
        };
        let before = &rest[..open];
        if let Some(before) = before.strip_suffix('!') {
            // A picture shows no text.
            out.push_source(before);
        } else {
            out.push_source(before);
            out.push_source(label);
            let shown = url.trim_start_matches("mailto:").trim_start_matches("tel:");
            if !shown.is_empty() && !label.contains(shown) {
                out.push_shown(" (");
                out.push_shown(shown);
                out.push_shown(")");
            }
        }
        rest = after;
    }
    out.push_source(rest);
    format!("{bullet}{}", out.finish())
}

/// Text in which some signs may be marks, and others are only shown.
#[derive(Default)]
struct Marked {
    /// Each character, and whether it can be a mark.
    chars: Vec<(char, bool)>,
}

impl Marked {
    /// Adds text as it is, such as an address.
    fn push_shown(&mut self, text: &str) {
        self.chars.extend(text.chars().map(|c| (c, false)));
    }

    /// Adds Markdown. A sign after a backslash is only a sign, and so is one in an address.
    fn push_source(&mut self, text: &str) {
        for piece in text.split_inclusive(char::is_whitespace) {
            if piece.contains("://") || piece.contains("www.") || piece.contains('@') {
                // Marks may still stand around an address, as in "**ana@example.com**".
                let is_mark = |c: char| matches!(c, '*' | '_' | '`');
                let inner = piece.trim_start_matches(is_mark);
                let start = piece.len() - inner.len();
                let inner = inner
                    .trim_end()
                    .trim_end_matches(|c| is_mark(c) || c == ',');
                let end = start + inner.len();
                self.push_marks(&piece[..start]);
                self.push_shown(inner);
                self.push_marks(&piece[end..]);
            } else {
                self.push_marks(piece);
            }
        }
    }

    fn push_marks(&mut self, text: &str) {
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match chars.peek() {
                Some(&next) if c == '\\' && next.is_ascii_punctuation() => {
                    self.chars.push((next, false));
                    chars.next();
                }
                _ => self.chars.push((c, matches!(c, '*' | '_' | '`'))),
            }
        }
    }

    /// The text without the marks that come in pairs. Any other sign is the person's own: the
    /// star in "Maths (A*)" and "5* hotel" stays.
    fn finish(mut self) -> String {
        self.pair_code();
        self.pair_emphasis();
        // A mark that is still one has found no partner.
        self.chars
            .into_iter()
            .filter(|(c, _)| *c != REMOVED)
            .map(|(c, _)| c)
            .collect()
    }

    /// Runs of one sign that may be marks: where each starts, and how long it is.
    fn runs(&self, signs: &[char]) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for (at, (c, is_mark)) in self.chars.iter().enumerate() {
            if !is_mark || !signs.contains(c) {
                continue;
            }
            match out.last_mut() {
                Some((start, length)) if *start + *length == at && self.chars[*start].0 == *c => {
                    *length += 1;
                }
                _ => out.push((at, 1)),
            }
        }
        out
    }

    /// Takes away the marks around code. What stands between them is shown as it is.
    fn pair_code(&mut self) {
        let mut open: Option<(usize, usize)> = None;
        for (start, length) in self.runs(&['`']) {
            match open {
                Some((from, opening)) if opening == length => {
                    self.remove(from, length);
                    self.remove(start, length);
                    for (_, is_mark) in &mut self.chars[from..start + length] {
                        *is_mark = false;
                    }
                    open = None;
                }
                None => open = Some((start, length)),
                Some(_) => {}
            }
        }
    }

    /// Takes away emphasis: an opening mark before a word and a closing one after it, of the
    /// same length. `***` can be closed by `*` and `**`, and the other way round.
    fn pair_emphasis(&mut self) {
        // The latest opening marks. Only a few can be open at once in real text.
        const MOST_OPEN: usize = 20;
        let mut open: Vec<(usize, usize)> = Vec::new();
        for (start, length) in self.runs(&['*', '_']) {
            let end = start + length;
            let before = start.checked_sub(1).map(|at| self.chars[at].0);
            let after = self.chars.get(end).map(|(c, _)| *c);
            let is_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            let is_space = |c: Option<char>| c.is_none_or(char::is_whitespace);
            if is_word(before) && is_word(after) {
                // "snake_case" and "2*3"
                continue;
            }
            let sign = self.chars[start].0;
            // Next to a sign on both sides, as in "(*", a mark goes with the word.
            let closes = !is_space(before) && !is_word(after);
            let opens = !is_space(after) && !is_word(before);
            let (mut from, mut left) = (start, length);
            while closes && left > 0 {
                let same_sign = |(at, _): &(usize, usize)| self.chars[*at].0 == sign;
                let fits = |(_, size): &(usize, usize)| *size == left || *size == 3 && left < 3;
                let partner = open
                    .iter()
                    .rposition(|one| same_sign(one) && fits(one))
                    .or_else(|| {
                        let inner = open.iter().rposition(same_sign)?;
                        (left == 3 && open[inner].1 < 3).then_some(inner)
                    });
                let Some(partner) = partner else {
                    break;
                };
                let (at, size) = open[partner];
                let pair = size.min(left);
                self.remove(at + size - pair, pair);
                self.remove(from, pair);
                open.truncate(partner);
                if size > pair {
                    open.push((at, size - pair));
                }
                from += pair;
                left -= pair;
            }
            if opens && left == length {
                if open.len() == MOST_OPEN {
                    open.remove(0);
                }
                open.push((start, length));
            }
        }
    }

    fn remove(&mut self, start: usize, length: usize) {
        for one in &mut self.chars[start..start + length] {
            *one = (REMOVED, false);
        }
    }
}

/// Stands in for a mark that was taken away. No text has it: `tidy` drops control characters.
const REMOVED: char = '\0';

/// The label and address of a link at the start of the text, and what follows it. Neither holds
/// another `[`, so the search stops there, and a line of brackets is read in one pass.
fn link(text: &str) -> Option<(&str, &str, &str)> {
    let rest = text.strip_prefix('[')?;
    let end = rest.find('[').unwrap_or(rest.len());
    let (label, more) = rest[..end].split_once("](")?;
    let (url, _) = more.split_once(')')?;
    let after = &rest[label.len() + "](".len() + url.len() + ")".len()..];
    Some((label, url, after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::{CvError, MAX_TEXT_CHARS};
    use std::time::{Duration, Instant};

    #[test]
    fn keeps_words_and_drops_marks() {
        let (text, layout) = to_text(
            "# Ana Ruiz\n[ana@example.com](mailto:ana@example.com) | [Site](https://ana.example)\n\n## Experience\n**Nurse**, *City Hospital*\n* Cared for __28__ patients\n- Used snake_case and `code`\n---\n![me](me.png)\n",
        );
        assert_eq!(layout, CvLayout::default());
        let text = crate::read::plain::tidy(&text);
        assert_eq!(
            text,
            "Ana Ruiz\nana@example.com | Site (https://ana.example)\n\nExperience\nNurse, City Hospital\n- Cared for 28 patients\n- Used snake_case and code"
        );
    }

    #[test]
    fn what_the_person_wrote_stays() {
        for text in [
            "Maths (A*)",
            "5* hotel",
            "Maths A*, Physics A* and Art B",
            "4* and 5* hotels",
            "C# and F#",
            "snake_case and 2*3*4",
            "a * b",
            "*nix servers",
            "Rated 5*",
            ">90% of guests came back",
            "It's a ` sign",
            "https://example.com/_ana_/*x*",
            "ana_ruiz_@example.com",
            "C:\\Users",
            "50% * 2",
        ] {
            assert_eq!(inline(without_quote_marks(text)), text, "{text}");
            let whole = crate::read(text.as_bytes(), "cv.md").unwrap().text;
            assert_eq!(whole, text, "{text}");
        }
        for (source, text) in [
            ("## Skills: Java, C#", "Skills: Java, C#"),
            ("## Skills: Java, C# ##", "Skills: Java, C#"),
            ("# Skills #", "Skills"),
            ("**5* hotel**", "5* hotel"),
            ("**Maths (A*)**", "Maths (A*)"),
            ("*Maths* (A*)", "Maths (A*)"),
            ("**Maths**: A*, *Art*: A*", "Maths: A*, Art: A*"),
            ("***Nurse***", "Nurse"),
            ("**Nurse *and* cook**", "Nurse and cook"),
            ("**Nurse and *cook***", "Nurse and cook"),
            ("***Nurse* and cook**", "Nurse and cook"),
            ("__Nurse__, _cook_", "Nurse, cook"),
            ("(*Nurse*)", "(Nurse)"),
            (
                "**[Site](https://a.example/_x_)**",
                "Site (https://a.example/_x_)",
            ),
            ("**ana_r@example.com**", "ana_r@example.com"),
            (
                "5\\* hotel, \\*not\\* marked, C\\#",
                "5* hotel, *not* marked, C#",
            ),
            ("`**kwargs` and ``a ` b``", "**kwargs and a ` b"),
            ("* A* in Maths", "- A* in Maths"),
            ("> Quoted", "Quoted"),
            ("> > Quoted", "Quoted"),
            ("Nurse\n* * *\nCook", "Nurse\n\nCook"),
        ] {
            let read = crate::read(source.as_bytes(), "cv.md").unwrap().text;
            assert_eq!(read, text, "{source}");
        }
    }

    #[test]
    fn a_line_of_marks_does_not_take_long() {
        for marks in ["*a ", "a* ", "`", "` `` ", "_*", "**a *b "] {
            let source = marks.repeat(MAX_TEXT_CHARS / marks.len());
            let start = Instant::now();
            let _ = to_text(&source);
            assert!(start.elapsed() < Duration::from_secs(5), "{marks}");
        }
    }

    #[test]
    fn a_line_of_brackets_does_not_take_long() {
        for brackets in ["[", "[a](", "[a]", "]("] {
            let source = brackets.repeat(MAX_TEXT_CHARS / brackets.len());
            let start = Instant::now();
            let _ = to_text(&source);
            assert!(start.elapsed() < Duration::from_secs(5), "{brackets}");
        }
        let long = "[".repeat(MAX_TEXT_CHARS + 1);
        assert_eq!(
            crate::read(long.as_bytes(), "cv.md"),
            Err(CvError::TooLarge)
        );
    }

    #[test]
    fn counts_tables() {
        let (text, layout) = to_text("| Skill | Level |\n|---|---|\n| Excel | High |\n\nAfter");
        assert_eq!(layout.tables, 1);
        assert!(layout.table_characters > 15);
        assert!(text.contains("Excel  High"));
    }

    #[test]
    fn odd_brackets_are_kept() {
        assert_eq!(inline("a [b] [c"), "a [b] [c");
        assert_eq!(inline("[[x]](y) ok"), "[x] (y) ok");
        assert_eq!(inline("[a](b) and [c](d)!"), "a (b) and c (d)!");
    }
}
