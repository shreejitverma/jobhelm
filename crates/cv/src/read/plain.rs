//! Plain text: encodings, and tidying shared by every format.

use super::CvError;

/// Windows-1252 characters for bytes 0x80 to 0x9F; the rest of that encoding is Latin-1.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// Decodes UTF-8, UTF-16 with a byte order mark, or Windows-1252.
pub(super) fn decode(bytes: &[u8]) -> Result<String, CvError> {
    let utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| read(*pair))
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Ok(utf16(rest, u16::from_le_bytes));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Ok(utf16(rest, u16::from_be_bytes));
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.contains(&0) {
        return Err(CvError::Unsupported("this kind of file"));
    }
    Ok(match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes
            .iter()
            .map(|&byte| match byte {
                0x80..=0x9F => WINDOWS_1252[usize::from(byte - 0x80)],
                _ => char::from(byte),
            })
            .collect(),
    })
}

/// Makes text from any source look the same: one kind of space, line end, and bullet, no
/// joined letters or control characters, and at most one empty line in a row.
pub(super) fn tidy(text: &str) -> String {
    let text = text
        .replace("\r\n", "\n")
        .replace(['\r', '\u{b}', '\u{c}', '\u{2028}', '\u{2029}'], "\n");
    let mut out = String::with_capacity(text.len());
    let mut blank = true;
    for line in text.split('\n') {
        let line = tidy_line(line);
        if line.is_empty() {
            if !blank {
                out.push('\n');
            }
            blank = true;
        } else {
            out.push_str(&line);
            out.push('\n');
            blank = false;
        }
    }
    out.truncate(out.trim_end().len());
    out
}

fn tidy_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        match c {
            '\u{fb00}' => out.push_str("ff"),
            '\u{fb01}' => out.push_str("fi"),
            '\u{fb02}' => out.push_str("fl"),
            '\u{fb03}' => out.push_str("ffi"),
            '\u{fb04}' => out.push_str("ffl"),
            '\u{fb05}' | '\u{fb06}' => out.push_str("st"),
            // Soft hyphens and zero-width characters show nothing.
            '\u{ad}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}' => {}
            // The two joiners are part of the spelling in Persian and Hindi, and hold some
            // emoji together. After a Latin letter they only keep two letters from touching.
            '\u{200c}' | '\u{200d}' => {
                let previous = out.chars().next_back();
                if previous.is_some_and(|c| !c.is_whitespace() && !is_latin(c)) {
                    out.push(c);
                }
            }
            c if c.is_whitespace() => {
                if !out.is_empty() && !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    let line = out.trim_end();
    match strip_bullet(line) {
        Some("") => String::new(),
        Some(rest) => format!("- {rest}"),
        None => line.to_owned(),
    }
}

/// ASCII, and the letters with accents that European languages add to it.
const fn is_latin(c: char) -> bool {
    matches!(c, '\0'..='\u{24f}' | '\u{1e00}'..='\u{1eff}')
}

/// The text after a bullet, if the line starts with one.
fn strip_bullet(line: &str) -> Option<&str> {
    let mut chars = line.chars();
    let first = chars.next()?;
    let rest = chars.as_str();
    match first {
        // Word writes its bullets with symbol fonts, which land in the private use area.
        '•'
        | '◦'
        | '▪'
        | '▫'
        | '●'
        | '○'
        | '■'
        | '□'
        | '‣'
        | '⁃'
        | '∙'
        | '·'
        | '➢'
        | '➤'
        | '►'
        | '▶'
        | '✓'
        | '✔'
        | '❖'
        | '◆'
        | '◇'
        | '\u{f000}'..='\u{f0ff}' => Some(rest.trim_start()),
        '-' | '*' | '–' | '—' | 'o' | '+' if rest.starts_with(' ') => Some(rest.trim_start()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_common_encodings() {
        assert_eq!(decode("Zoë".as_bytes()).unwrap(), "Zoë");
        assert_eq!(decode(b"\xEF\xBB\xBFZo\xC3\xAB").unwrap(), "Zoë");
        assert_eq!(decode(b"Zo\xEB \x96 \x95").unwrap(), "Zoë – •");
        assert_eq!(decode(b"\xFF\xFEH\0i\0").unwrap(), "Hi");
        assert_eq!(decode(b"\xFE\xFF\0H\0i").unwrap(), "Hi");
        assert!(decode(b"\x7fELF\0\0").is_err());
    }

    #[test]
    fn joiners_stay_where_they_spell_something() {
        for text in [
            "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}",
            "\u{915}\u{94d}\u{200d}\u{937}",
            "\u{930}\u{94d}\u{200d}\u{92f}",
            "\u{1f469}\u{200d}\u{1f4bb} Developer",
            "\u{1f3f3}\u{fe0f}\u{200d}\u{1f308}",
        ] {
            assert_eq!(tidy(text), text);
            assert_eq!(crate::from_text(text).unwrap().text, text);
        }
        assert_eq!(
            tidy("Auf\u{200c}lage \u{200d}\n\u{200c}\nEnd"),
            "Auflage\n\nEnd"
        );
    }

    #[test]
    fn tidies_lines_bullets_and_letters() {
        let raw = "  Jo\u{a0} Bloggs \r\n\r\n\r\n\u{f0b7}\tO\u{fb03}ce\u{200b} work\n• \n* Led\n*not a bullet*\n\n";
        assert_eq!(
            tidy(raw),
            "Jo Bloggs\n\n- Office work\n\n- Led\n*not a bullet*"
        );
    }
}
