//! Cleans untrusted text from mail.

/// Characters that hide, reorder, or control text instead of being read.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200c}' | '\u{200e}' | '\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// Text on one line.
pub(crate) fn one_line(text: &str) -> String {
    let visible: String = text
        .chars()
        .map(|c| {
            if c.is_whitespace() || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .filter(|&c| !is_hidden(c))
        .collect();
    visible.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text with its lines kept, at most one blank line between paragraphs.
pub(crate) fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut blank = false;
    for line in text.lines().map(one_line) {
        if line.is_empty() {
            blank = true;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank { "\n\n" } else { "\n" });
        }
        blank = false;
        out.push_str(&line);
    }
    out
}

/// The first `count` characters.
pub(crate) fn start(text: &str, count: usize) -> &str {
    text.char_indices()
        .nth(count)
        .map_or(text, |(end, _)| &text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_are_removed() {
        assert_eq!(
            one_line("Interview \u{202e}gnp.exe\u{1b}[31m\r\n\tnow\u{200b}"),
            "Interview gnp.exe [31m now"
        );
        assert_eq!(plain("a\u{1b}[2Jb\r\n\r\n\r\n c\nd"), "a [2Jb\n\nc\nd");
        assert_eq!(start("\u{e9}\u{e9}\u{e9}", 2), "\u{e9}\u{e9}");
    }
}
