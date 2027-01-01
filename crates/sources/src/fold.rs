//! One spelling for names that people write in many ways.
//!
//! The data tool in `examples/build_data.rs` includes this file, so the keys it
//! writes are exactly the ones looked up here.

use icu_normalizer::DecomposingNormalizerBorrowed;

/// Lower-case words without accents or punctuation: "Köln-Süd" is "koln sud".
/// Dots and apostrophes join ("St. John's" is "st johns"); other marks separate.
pub(crate) fn fold(text: &str) -> String {
    let mut folded = Folded {
        out: String::with_capacity(text.len()),
        space: false,
    };
    if text.is_ascii() {
        text.chars().for_each(|c| folded.read(c));
    } else {
        DecomposingNormalizerBorrowed::new_nfkd()
            .normalize_iter(text.chars())
            .for_each(|c| folded.read(c));
    }
    folded.out
}

struct Folded {
    out: String,
    /// A word ended, so the next letter needs a space before it.
    space: bool,
}

impl Folded {
    fn read(&mut self, c: char) {
        match c {
            '.' | '\'' | '\u{2019}' | '\u{2018}' | '`' | '\u{2bb}' | '\u{2bc}'
            // Accents, once they are apart from their letter.
            | '\u{300}'..='\u{36f}' => {}
            '\u{df}' => self.write("ss"),
            '\u{e6}' | '\u{c6}' => self.write("ae"),
            '\u{153}' | '\u{152}' => self.write("oe"),
            '\u{f8}' | '\u{d8}' => self.write("o"),
            '\u{142}' | '\u{141}' => self.write("l"),
            '\u{111}' | '\u{110}' | '\u{f0}' | '\u{d0}' => self.write("d"),
            '\u{131}' => self.write("i"),
            '\u{fe}' | '\u{de}' => self.write("th"),
            c if c.is_alphanumeric() => {
                self.write("");
                self.out.extend(c.to_lowercase());
            }
            _ => self.space = true,
        }
    }

    fn write(&mut self, letters: &str) {
        if self.space && !self.out.is_empty() {
            self.out.push(' ');
        }
        self.space = false;
        self.out.push_str(letters);
    }
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn one_spelling() {
        for (text, folded) in [
            ("K\u{f6}ln-S\u{fc}d", "koln sud"),
            ("  St. John's ", "st johns"),
            ("H&M Group", "h m group"),
            (
                "Stra\u{df}e \u{d8}stfold \u{141}\u{f3}d\u{17a}",
                "strasse ostfold lodz",
            ),
            ("\u{c6}ther \u{131}\u{15f}\u{131}k", "aether isik"),
            ("\u{ff21}\u{ff22}", "ab"),
            ("\u{5317}\u{4eac} 2", "\u{5317}\u{4eac} 2"),
            ("-- ", ""),
        ] {
            assert_eq!(fold(text), folded);
        }
    }
}
