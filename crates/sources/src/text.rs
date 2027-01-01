//! Turns untrusted HTML and text into clean plain text.

use std::cell::{Cell, RefCell};

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts, states,
};

/// Longest description kept. Real ones are far shorter.
const MAX_DESCRIPTION_CHARS: usize = 60_000;

/// Most HTML read for one posting, in characters. Some of it takes time that grows
/// with the square of its length.
const MAX_HTML_CHARS: usize = 200_000;

/// Characters that hide, reorder, or control text instead of being read.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// Text on one line: for titles, names, and places.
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
    let mut out = String::with_capacity(text.len());
    let mut blank = false;
    for line in text.split(['\n', '\r', '\u{2028}', '\u{2029}', '\u{85}']) {
        let line = one_line(line);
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
    if let Some((end, _)) = out.char_indices().nth(MAX_DESCRIPTION_CHARS) {
        out.truncate(end);
    }
    out
}

/// The first `count` characters.
pub(crate) fn start(text: &str, count: usize) -> &str {
    text.char_indices()
        .nth(count)
        .map_or(text, |(end, _)| &text[..end])
}

/// The readable text of an HTML fragment. Scripts, styles, and comments are
/// dropped; paragraphs and list items keep their lines.
pub(crate) fn from_html(html: &str) -> String {
    plain(&tokenize(html, true))
}

/// Undoes one level of HTML escaping, for sources that send escaped HTML.
pub(crate) fn unescape(escaped: &str) -> String {
    tokenize(escaped, false)
}

fn tokenize(html: &str, format: bool) -> String {
    let html = start(html, MAX_HTML_CHARS);
    let sink = Sink {
        out: RefCell::new(String::with_capacity(html.len())),
        item_starts: Cell::new(false),
        skipping: Cell::new(false),
        format,
    };
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
    // The sink never asks to run a script, so one call reads everything.
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink.out.into_inner()
}

struct Sink {
    out: RefCell<String>,
    /// Only spaces were written since the dash of a list item.
    item_starts: Cell<bool>,
    /// Inside `<script>`, `<style>`, or another element nobody reads.
    skipping: Cell<bool>,
    /// Write line breaks for block elements.
    format: bool,
}

impl Sink {
    fn tag(&self, tag: &Tag) -> TokenSinkResult<()> {
        let name = &*tag.name;
        let start = tag.kind == TagKind::StartTag;
        if matches!(
            name,
            "script" | "style" | "title" | "textarea" | "noscript" | "iframe"
        ) {
            self.skipping.set(start && !tag.self_closing);
            if start && !tag.self_closing {
                let kind = if matches!(name, "title" | "textarea") {
                    states::RawKind::Rcdata
                } else {
                    states::RawKind::Rawtext
                };
                return TokenSinkResult::RawData(kind);
            }
            return TokenSinkResult::Continue;
        }
        if self.format {
            // `<li><p>` is one list item, not a bullet and then a paragraph.
            if start && self.item_starts.get() {
                return TokenSinkResult::Continue;
            }
            let mut out = self.out.borrow_mut();
            let before = out.len();
            match name {
                "li" if start => out.push_str("\n- "),
                "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "table" | "hr"
                | "blockquote" | "pre" | "section" | "article" => out.push_str("\n\n"),
                "br" | "div" | "tr" | "dt" | "dd" | "header" | "footer" => out.push('\n'),
                "td" | "th" => out.push(' '),
                _ => {}
            }
            if name == "li" && start {
                self.item_starts.set(true);
            } else if out[before..].contains('\n') {
                self.item_starts.set(false);
            }
        }
        TokenSinkResult::Continue
    }
}

impl TokenSink for Sink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        match token {
            Token::CharacterTokens(text) if !self.skipping.get() => {
                let words = text.trim_end_matches([' ', '\n', '\r', '\t']);
                if !words.is_empty() {
                    let is_dash = words == "-" && self.out.borrow().ends_with('\n');
                    self.item_starts.set(is_dash);
                }
                if self.format {
                    // Line breaks in HTML source are only spaces.
                    self.out.borrow_mut().extend(text.chars().map(|c| {
                        if matches!(c, '\n' | '\r' | '\t') {
                            ' '
                        } else {
                            c
                        }
                    }));
                } else {
                    self.out.borrow_mut().push_str(&text);
                }
                TokenSinkResult::Continue
            }
            Token::TagToken(tag) => self.tag(&tag),
            _ => TokenSinkResult::Continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_becomes_readable_lines() {
        let html = "<h2>About us</h2>\n<p>We care for\n people &amp; pets&nbsp;daily.</p>\
            <ul><li>Warm <b>heart</b></li><li><p>Clean licence</p></li>\n<li>\n  <p>Own car</p>\n</li></ul>Apply<br>soon &#8211; now";
        assert_eq!(
            from_html(html),
            "About us\n\nWe care for people & pets daily.\n\n- Warm heart\n- Clean licence\n\n- Own car\n\nApply\nsoon \u{2013} now"
        );
    }

    #[test]
    fn many_spaces_and_tags_are_read_quickly() {
        let html = format!("{}{}end", " ".repeat(80_000), "<b>".repeat(30_000));
        let start = std::time::Instant::now();
        assert_eq!(from_html(&html), "end");
        // One tag with more attributes than the longest text that is read can hold.
        let names: Vec<String> = (0..1_000_000).map(|at| format!("a{at}")).collect();
        let attributes = names.join(" ");
        assert_eq!(from_html(&format!("Nurse<b {attributes}>")), "Nurse");
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn scripts_styles_and_comments_are_dropped() {
        let html = "<style>p{x:1}</style>a<script>if (1 < 2) alert('<p>x</p>')</script>b<!-- c -->d\
            <title>no</title><iframe src=x>no</iframe>e";
        assert_eq!(from_html(html), "abde");
    }

    #[test]
    fn an_unclosed_tag_or_script_does_not_leak_markup() {
        assert_eq!(from_html("fine <script>steal()"), "fine");
        assert_eq!(from_html("fine <a href='x"), "fine");
        assert_eq!(from_html("1 < 2 and 3 > 2"), "1 < 2 and 3 > 2");
    }

    #[test]
    fn hidden_characters_are_removed() {
        let text = "Nurse \u{202e}gnp.exe\u{1b}[31m\u{200b}\u{e0041}\u{feff} Z\u{fc}rich";
        assert_eq!(one_line(text), "Nurse gnp.exe [31m Z\u{fc}rich");
        assert_eq!(from_html("a&#x202e;b&#27;c"), "ab c");
    }

    #[test]
    fn escaped_html_is_unescaped_once() {
        assert_eq!(
            unescape("&lt;p&gt;Tea &amp;amp; cake&lt;/p&gt;"),
            "<p>Tea &amp; cake</p>"
        );
        assert_eq!(
            from_html(&unescape("&lt;p&gt;Tea &amp;amp; cake&lt;/p&gt;")),
            "Tea & cake"
        );
    }

    #[test]
    fn blank_lines_collapse_and_length_is_capped() {
        assert_eq!(plain("a\n\n \n\nb\r\nc"), "a\n\nb\n\nc");
        assert_eq!(
            plain(&"\u{e9}".repeat(70_000)).chars().count(),
            MAX_DESCRIPTION_CHARS
        );
    }
}
