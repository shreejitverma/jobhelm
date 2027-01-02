//! Words: splitting, folding, and finding terms however they are written.

/// A word and where it is in the text, in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token {
    /// Lower case, without accents or a plural ending.
    pub stem: String,
    pub start: usize,
    pub end: usize,
}

/// Splits text into words. `C++`, `C#`, `.NET`, `Node.js`, `R&D`, and `driver's` stay whole;
/// hyphens and slashes separate, and so does a version: `C++17` is `C++` and `17`.
pub(crate) fn tokens(text: &str) -> Vec<Token> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |index: usize| chars.get(index).map(|&(_, c)| c);
    let is_word = |index: usize| at(index).is_some_and(char::is_alphanumeric);
    let mut out = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let dotted = at(index) == Some('.')
            && at(index + 1).is_some_and(char::is_alphabetic)
            && (index == 0
                || at(index - 1).is_some_and(|c| c.is_whitespace() || "(,/#+".contains(c)));
        if !is_word(index) && !dotted {
            index += 1;
            continue;
        }
        let first = index;
        index += 1;
        while let Some(c) = at(index) {
            let joins = match c {
                // `C#.NET` is two names.
                '.' if matches!(at(index - 1), Some('+' | '#')) => false,
                '.' | '\'' | '\u{2019}' | '&' => is_word(index + 1),
                '+' | '#' | '\u{266f}' => {
                    let versioned = at(index + 1).is_some_and(|c| c.is_ascii_digit())
                        && at(first).is_some_and(|c| c.is_ascii_alphabetic())
                        && (index == first + 1 || at(index - 1) == Some('+'));
                    !is_word(index + 1) || versioned
                }
                // A digit after a sign is the version.
                _ if matches!(at(index - 1), Some('+' | '#' | '\u{266f}')) => false,
                // Combining marks belong to the letter before, and joiners to both letters.
                '\u{300}'..='\u{36f}' | '\u{200c}' | '\u{200d}' => true,
                _ => c.is_alphanumeric(),
            };
            if !joins {
                break;
            }
            index += 1;
        }
        let start = chars[first].0;
        let end = chars.get(index).map_or(text.len(), |&(at, _)| at);
        out.push(Token {
            stem: stem(&fold(&text[start..end])),
            start,
            end,
        });
    }
    out
}

/// Lower case, straight quotes, and no accents on Latin letters.
pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{300}'..='\u{36f}' | '\u{200c}' | '\u{200d}'))
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{266f}' => '#',
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            c => c,
        })
        .collect()
}

/// Removes a possessive and a plural ending. It only has to treat both sides alike.
fn stem(word: &str) -> String {
    let word = word.strip_suffix("'s").unwrap_or(word);
    let word = word.replace(['\'', '.'], "");
    if word.len() <= 3 || !word.is_ascii() {
        return word;
    }
    if let Some(base) = word.strip_suffix("ies")
        && base.len() > 1
    {
        return format!("{base}y");
    }
    for ending in ["sses", "ches", "shes", "xes"] {
        if word.ends_with(ending) {
            return word[..word.len() - 2].to_owned();
        }
    }
    if word.ends_with('s') && !["ss", "us", "is"].iter().any(|end| word.ends_with(end)) {
        return word[..word.len() - 1].to_owned();
    }
    word
}

/// A Markdown heading without the `#` marks that close it. They stand after a space, so "C#"
/// keeps its sign.
pub(crate) fn without_closing_marks(heading: &str) -> &str {
    let text = heading.trim_end();
    let without = text.trim_end_matches('#');
    if without.is_empty() || without.ends_with(char::is_whitespace) {
        without.trim_end()
    } else {
        text
    }
}

/// The longest term, in words, that is looked for.
pub(crate) const MAX_TERM_WORDS: usize = 6;

/// The form two spellings share: `front end`, `front-end`, and `Frontends` are all `frontend`.
pub(crate) fn key(text: &str) -> String {
    tokens(text).into_iter().map(|token| token.stem).collect()
}

/// Calls `found` with the key, first token, and last token of every phrase in `text` that
/// could be a term. Phrases do not cross a comma, a line, or other punctuation.
pub(crate) fn phrases(text: &str, tokens: &[Token], mut found: impl FnMut(&str, usize, usize)) {
    for first in 0..tokens.len() {
        let mut joined = String::new();
        for (last, token) in tokens.iter().enumerate().skip(first).take(MAX_TERM_WORDS) {
            if last > first {
                let between = &text[tokens[last - 1].end..token.start];
                if !between
                    .chars()
                    .all(|c| matches!(c, ' ' | '-' | '/' | '\u{2010}' | '\u{2011}'))
                {
                    break;
                }
            }
            joined.push_str(&token.stem);
            // Two initials in a row are not an abbreviation: `c i` is not `CI`.
            if last == first || joined.len() >= 4 {
                found(&joined, first, last);
            }
        }
    }
}

/// Up to `limit` characters of a line, cut at a word.
pub(crate) fn excerpt(text: &str, limit: usize) -> String {
    let text = text.trim();
    let Some((cut, _)) = text.char_indices().nth(limit) else {
        return text.to_owned();
    };
    let start = &text[..cut];
    let start = start.rsplit_once(' ').map_or(start, |(start, _)| start);
    format!("{}...", start.trim_end())
}

/// Like [`excerpt`], with what starts at byte `at` in it.
pub(crate) fn excerpt_with(text: &str, at: usize, limit: usize) -> String {
    let before = text[..at].chars().count();
    let Some(skipped) = before.checked_sub(limit / 2).filter(|&skipped| skipped > 0) else {
        return excerpt(text, limit);
    };
    let from = text
        .char_indices()
        .nth(skipped)
        .map_or(at, |(from, _)| from);
    let from = text[from..at]
        .find(' ')
        .map_or(at, |space| from + space + 1);
    format!("...{}", excerpt(&text[from..], limit))
}

/// Words, for judging length. Scripts without spaces count two characters as a word.
pub(crate) fn count_words(text: &str) -> usize {
    let is_wide = |c: &char| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}');
    let wide = text.chars().filter(is_wide).count();
    let spaced = text
        .split_whitespace()
        .filter(|word| word.chars().any(|c| c.is_alphanumeric() && !is_wide(&c)))
        .count();
    spaced + wide / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_words_and_keeps_names_whole() {
        let words = |text: &str| -> Vec<String> {
            tokens(text)
                .iter()
                .map(|token| text[token.start..token.end].to_owned())
                .collect()
        };
        assert_eq!(
            words("C++, C#, .NET/Node.js and R&D. A driver’s CI/CD"),
            [
                "C++",
                "C#",
                ".NET",
                "Node.js",
                "and",
                "R&D",
                "A",
                "driver’s",
                "CI",
                "CD"
            ]
        );
        assert_eq!(words("end. Next"), ["end", "Next"]);
        assert_eq!(
            words("C++17, C#10 and F#. A+ and 2+2"),
            ["C++", "17", "C#", "10", "and", "F#", "A+", "and", "2", "2"]
        );
        assert_eq!(words("C#.NET"), ["C#", ".NET"]);
        assert_eq!(key("C\u{266f}"), key("C#"));
        // Persian writes a joiner inside a word.
        assert_eq!(words("\u{645}\u{6cc}\u{200c}\u{62e}\u{648}").len(), 1);
    }

    #[test]
    fn spellings_share_a_key() {
        for (a, b) in [
            ("front end", "Front-Ends"),
            ("frontend", "front-end"),
            ("B.Sc.", "BSc"),
            ("driver's licence", "Drivers licences"),
            ("therapies", "therapy"),
            ("résumé", "resume"),
            ("Node.js", "NodeJS"),
        ] {
            assert_eq!(key(a), key(b), "{a} and {b}");
        }
        assert_ne!(key("analysis"), key("analysi"));
        assert_ne!(key("C"), key("C++"));
    }

    #[test]
    fn phrases_stop_at_punctuation() {
        let text = "wound care, first aid";
        let mut seen = Vec::new();
        phrases(text, &tokens(text), |key, _, _| seen.push(key.to_owned()));
        assert_eq!(
            seen,
            ["wound", "woundcare", "care", "first", "firstaid", "aid"]
        );
    }

    #[test]
    fn excerpts_and_counts() {
        assert_eq!(excerpt("one two three", 9), "one two...");
        assert_eq!(excerpt("ééé", 2), "éé...");
        assert_eq!(excerpt_with("one two three", 4, 9), "one two...");
        assert_eq!(excerpt_with("one two three four", 8, 9), "...three...");
        assert_eq!(excerpt_with("one éé three four", 15, 9), "...four");
        assert_eq!(count_words("a - b & c2"), 3);
        assert_eq!(count_words("看護師として"), 3);
    }
}
