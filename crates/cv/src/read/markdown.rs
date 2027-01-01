//! Markdown to plain text, for the marks people use in a CV.

use crate::model::CvLayout;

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
            out.push_str(&inline(
                line[marks..].trim().trim_end_matches('#').trim_end(),
            ));
        } else if line.len() >= 3
            && ['-', '*', '_', '=']
                .iter()
                .any(|&c| line.chars().all(|d| d == c))
        {
            // A rule, or the underline of a heading.
        } else {
            out.push_str(&inline(line.trim_start_matches('>').trim_start()));
        }
        out.push('\n');
    }
    (out, layout)
}

/// Removes emphasis and code marks, and turns `[text](url)` into `text (url)`.
fn inline(text: &str) -> String {
    let (bullet, text) = match text.strip_prefix("* ") {
        Some(rest) => ("- ", rest),
        None => ("", text),
    };
    let mut out = String::from(bullet);
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some((label, url, after)) = link(&rest[open..]) else {
            out.push_str(&rest[..=open]);
            rest = &rest[open + 1..];
            continue;
        };
        let before = &rest[..open];
        if let Some(before) = before.strip_suffix('!') {
            // A picture shows no text.
            out.push_str(before);
        } else {
            out.push_str(before);
            out.push_str(label);
            let shown = url.trim_start_matches("mailto:").trim_start_matches("tel:");
            if !shown.is_empty() && !label.contains(shown) {
                out.push_str(" (");
                out.push_str(shown);
                out.push(')');
            }
        }
        rest = after;
    }
    out.push_str(rest);
    let out = out.replace("**", "").replace("__", "").replace('`', "");
    strip_emphasis(&out)
}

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

/// Removes single `*` and `_` that wrap a word or phrase, and keeps those inside words.
fn strip_emphasis(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let is_word = |index: Option<usize>| {
        index
            .and_then(|index| chars.get(index))
            .is_some_and(|c| c.is_alphanumeric())
    };
    chars
        .iter()
        .enumerate()
        .filter(|&(index, &c)| {
            let inside = is_word(index.checked_sub(1)) && is_word(Some(index + 1));
            let alone = chars.get(index + 1).is_none_or(|next| next.is_whitespace())
                && index
                    .checked_sub(1)
                    .is_none_or(|before| chars[before].is_whitespace());
            !matches!(c, '*' | '_') || inside || alone
        })
        .map(|(_, &c)| c)
        .collect()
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
