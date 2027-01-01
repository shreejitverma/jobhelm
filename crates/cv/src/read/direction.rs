//! Putting a line of a PDF back in the order it is read.
//!
//! A PDF says where each letter stands, and not in which order they are read. Hebrew and Arabic
//! run from right to left, and numbers and Latin words inside them from left to right. This
//! undoes, for one line, what the Unicode bidirectional algorithm did to show it.

/// Which way a piece of text runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Left,
    Right,
    Number,
    /// Spaces and signs, which follow what is around them.
    Neutral,
    /// A vowel sign or accent, which belongs to a letter.
    Mark,
}

fn way(text: &str) -> Way {
    let of = |c: char| match c {
        '0'..='9' | '\u{660}'..='\u{669}' | '\u{6f0}'..='\u{6f9}' => Way::Number,
        '\u{591}'..='\u{5bd}'
        | '\u{5bf}'
        | '\u{5c1}'
        | '\u{5c2}'
        | '\u{5c4}'
        | '\u{5c5}'
        | '\u{5c7}'
        | '\u{610}'..='\u{61a}'
        | '\u{64b}'..='\u{65f}'
        | '\u{670}'
        | '\u{6d6}'..='\u{6dc}' => Way::Mark,
        '\u{590}'..='\u{8ff}'
        | '\u{fb1d}'..='\u{fdff}'
        | '\u{fe70}'..='\u{fefc}'
        | '\u{10800}'..='\u{10fff}'
        | '\u{1e800}'..='\u{1efff}'
            if c.is_alphabetic() =>
        {
            Way::Right
        }
        c if c.is_alphabetic() => Way::Left,
        _ => Way::Neutral,
    };
    text.chars()
        .map(of)
        .find(|way| *way != Way::Neutral)
        .unwrap_or(Way::Neutral)
}

/// How many words run each way: to the right, and to the left. Words count and not letters,
/// since the names of programs are long.
pub(super) fn count<'a>(pieces: impl Iterator<Item = &'a str>) -> (usize, usize) {
    let (mut right, mut left) = (0, 0);
    let mut last = Way::Neutral;
    for piece in pieces {
        let way = way(piece);
        match way {
            Way::Left if last != way => right += 1,
            Way::Right if last != way => left += 1,
            Way::Mark => continue,
            _ => {}
        }
        last = way;
    }
    (right, left)
}

/// True when a line is read from the right. On a page that mostly is, a line can hold more
/// Latin letters than others, as in a list of programs, and a line of dates has none.
pub(super) fn is_right_to_left((right, left): (usize, usize), page_is: bool) -> bool {
    if page_is {
        left > 0 || right == 0
    } else {
        left > right
    }
}

/// Joins pieces that stand from left to right on the page, in the order they are read.
/// `right_to_left` is the direction of the whole line.
pub(super) fn join(pieces: &[String], right_to_left: bool) -> String {
    let mut ways: Vec<Way> = pieces.iter().map(|piece| way(piece)).collect();
    if !right_to_left && !ways.contains(&Way::Right) {
        return pieces.concat();
    }
    // A vowel sign goes with the letter at its left, where its own place starts, and is read
    // after it.
    let mut units: Vec<Vec<usize>> = Vec::new();
    for (index, way) in ways.iter_mut().enumerate() {
        match units.last_mut() {
            Some(unit) if *way == Way::Mark => unit.push(index),
            _ => {
                if *way == Way::Mark {
                    *way = Way::Right;
                }
                units.push(vec![index]);
            }
        }
    }
    let ways: Vec<Way> = units.iter().map(|unit| ways[unit[0]]).collect();
    let texts: Vec<&str> = units.iter().map(|unit| pieces[unit[0]].as_str()).collect();
    let levels = levels(&texts, &ways, right_to_left);

    // From the page to reading order: everything that runs to the left is turned round, and
    // then the numbers and words inside it once more.
    let mut order: Vec<usize> = (0..units.len()).collect();
    for least in [1, 2] {
        let mut from = 0;
        while from < order.len() {
            let length = order[from..]
                .iter()
                .take_while(|&&unit| levels[unit] >= least)
                .count();
            order[from..from + length].reverse();
            from += length.max(1);
        }
    }
    let letters = Letters::of(pieces);
    let write = |turn_brackets: bool| {
        let mut out = String::new();
        for &unit in &order {
            for c in units[unit].iter().flat_map(|&piece| pieces[piece].chars()) {
                match letters.of_form(c) {
                    Some(letters) => out.push_str(letters),
                    None if turn_brackets && levels[unit] == 1 => out.push(mirrored(c)),
                    None => out.push(c),
                }
            }
        }
        out
    };
    // Most PDFs name the bracket that is seen, and some the one that was written.
    let turned = write(true);
    if opens_before_it_closes(&turned) {
        turned
    } else {
        let as_named = write(false);
        if opens_before_it_closes(&as_named) {
            as_named
        } else {
            turned
        }
    }
}

fn opens_before_it_closes(text: &str) -> bool {
    let mut open = 0_usize;
    text.chars().all(|c| match c {
        '(' => {
            open += 1;
            true
        }
        ')' => {
            let was_open = open > 0;
            open = open.saturating_sub(1);
            was_open
        }
        _ => true,
    })
}

/// 0 for what runs to the right in a line that does, 1 for what runs to the left, and 2 for
/// numbers and Latin words inside that.
fn levels(texts: &[&str], ways: &[Way], right_to_left: bool) -> Vec<u8> {
    let count = ways.len();
    // The nearest letter or number on each side.
    let mut before = vec![Way::Neutral; count];
    let mut after = vec![Way::Neutral; count];
    for index in 1..count {
        let one = ways[index - 1];
        before[index] = if one == Way::Neutral {
            before[index - 1]
        } else {
            one
        };
    }
    for index in (0..count.saturating_sub(1)).rev() {
        let one = ways[index + 1];
        after[index] = if one == Way::Neutral {
            after[index + 1]
        } else {
            one
        };
    }
    // The nearest letter on each side, past any number.
    let mut letter_before = before.clone();
    let mut letter_after = after.clone();
    for index in 1..count {
        if matches!(ways[index - 1], Way::Neutral | Way::Number) {
            letter_before[index] = letter_before[index - 1];
        }
    }
    for index in (0..count.saturating_sub(1)).rev() {
        if matches!(ways[index + 1], Way::Neutral | Way::Number) {
            letter_after[index] = letter_after[index + 1];
        }
    }
    (0..count)
        .map(|index| {
            let digits = |at: Option<usize>| {
                at.and_then(|at| ways.get(at))
                    .is_some_and(|way| *way == Way::Number)
            };
            // "12.5", "10:30", and "2019-20" are one number.
            let in_number = matches!(texts[index], "." | "," | ":" | "/" | "-")
                && digits(index.checked_sub(1))
                && digits(Some(index + 1));
            let inside = letter_before[index] == Way::Right && letter_after[index] == Way::Right;
            match ways[index] {
                Way::Right | Way::Mark => 1,
                Way::Left => u8::from(right_to_left) * 2,
                Way::Number if right_to_left || inside => 2,
                Way::Neutral if in_number && (right_to_left || inside) => 2,
                Way::Neutral if right_to_left => {
                    let in_words = before[index] == Way::Left
                        && matches!(after[index], Way::Left | Way::Number);
                    1 + u8::from(in_words)
                }
                Way::Neutral if inside => 1,
                Way::Number | Way::Neutral => 0,
            }
        })
        .collect()
}

/// Brackets are drawn turned round in text that runs to the left.
const fn mirrored(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '\u{ab}' => '\u{bb}',
        '\u{bb}' => '\u{ab}',
        c => c,
    }
}

/// Fonts have up to four shapes of each Arabic letter, and a PDF may name the shape and not
/// the letter. Each entry is the first shape, how many there are, and the letter.
const FORMS: &[(u32, u32, &str)] = &[
    (0xfb56, 4, "\u{67e}"),
    (0xfb66, 4, "\u{679}"),
    (0xfb7a, 4, "\u{686}"),
    (0xfb88, 2, "\u{688}"),
    (0xfb8a, 2, "\u{698}"),
    (0xfb8c, 2, "\u{691}"),
    (0xfb8e, 4, "\u{6a9}"),
    (0xfb92, 4, "\u{6af}"),
    (0xfb9e, 2, "\u{6ba}"),
    (0xfba6, 4, "\u{6c1}"),
    (0xfbaa, 4, "\u{6be}"),
    (0xfbae, 2, "\u{6d2}"),
    (0xfbfc, 4, "\u{6cc}"),
    (0xfe80, 1, "\u{621}"),
    (0xfe81, 2, "\u{622}"),
    (0xfe83, 2, "\u{623}"),
    (0xfe85, 2, "\u{624}"),
    (0xfe87, 2, "\u{625}"),
    (0xfe89, 4, "\u{626}"),
    (0xfe8d, 2, "\u{627}"),
    (0xfe8f, 4, "\u{628}"),
    (0xfe93, 2, "\u{629}"),
    (0xfe95, 4, "\u{62a}"),
    (0xfe99, 4, "\u{62b}"),
    (0xfe9d, 4, "\u{62c}"),
    (0xfea1, 4, "\u{62d}"),
    (0xfea5, 4, "\u{62e}"),
    (0xfea9, 2, "\u{62f}"),
    (0xfeab, 2, "\u{630}"),
    (0xfead, 2, "\u{631}"),
    (0xfeaf, 2, "\u{632}"),
    (0xfeb1, 4, "\u{633}"),
    (0xfeb5, 4, "\u{634}"),
    (0xfeb9, 4, "\u{635}"),
    (0xfebd, 4, "\u{636}"),
    (0xfec1, 4, "\u{637}"),
    (0xfec5, 4, "\u{638}"),
    (0xfec9, 4, "\u{639}"),
    (0xfecd, 4, "\u{63a}"),
    (0xfed1, 4, "\u{641}"),
    (0xfed5, 4, "\u{642}"),
    (0xfed9, 4, "\u{643}"),
    (0xfedd, 4, "\u{644}"),
    (0xfee1, 4, "\u{645}"),
    (0xfee5, 4, "\u{646}"),
    (0xfee9, 4, "\u{647}"),
    (0xfeed, 2, "\u{648}"),
    (0xfeef, 2, "\u{649}"),
    (0xfef1, 4, "\u{64a}"),
    (0xfef5, 2, "\u{644}\u{622}"),
    (0xfef7, 2, "\u{644}\u{623}"),
    (0xfef9, 2, "\u{644}\u{625}"),
    (0xfefb, 2, "\u{644}\u{627}"),
];

/// Which letters a line can have. Arabic, Persian, and Urdu each have their own heh or yeh, and
/// some of their shapes are the same, so a PDF can name the wrong one. The other letters decide.
#[derive(Debug, Clone, Copy)]
struct Letters {
    /// Has letters that only Urdu and its neighbours have, with their two kinds of heh.
    urdu: bool,
    /// Has letters that Persian and Urdu have and Arabic does not.
    persian: bool,
}

impl Letters {
    fn of(pieces: &[String]) -> Self {
        let has = |test: fn(char) -> bool| pieces.iter().any(|piece| piece.contains(test));
        let urdu = has(|c| {
            matches!(c, '\u{679}' | '\u{688}' | '\u{691}' | '\u{6ba}' | '\u{6c1}'..='\u{6cb}' | '\u{6d0}'..='\u{6d5}')
                || matches!(
                    c,
                    '\u{fb66}'..='\u{fb69}' | '\u{fb88}' | '\u{fb89}' | '\u{fb8c}' | '\u{fb8d}'
                )
                || matches!(c, '\u{fb9e}'..='\u{fba9}' | '\u{fbae}'..='\u{fbfb}')
        });
        let persian = has(|c| {
            matches!(c, '\u{67e}' | '\u{686}' | '\u{698}' | '\u{6a9}' | '\u{6af}')
                || matches!(c, '\u{fb56}'..='\u{fb59}' | '\u{fb7a}'..='\u{fb7d}' | '\u{fb8a}' | '\u{fb8b}')
                || matches!(c, '\u{fb8e}'..='\u{fb95}' | '\u{fbfc}' | '\u{fbfd}')
        });
        Self {
            urdu,
            persian: persian || urdu,
        }
    }

    /// The letter that a shape stands for, when it is not the letter itself.
    fn of_form(self, c: char) -> Option<&'static str> {
        match c {
            '\u{6be}' | '\u{fbaa}'..='\u{fbad}' if !self.urdu => return Some("\u{647}"),
            '\u{6cc}' | '\u{fbfe}' | '\u{fbff}' if !self.persian => return Some("\u{64a}"),
            _ => {}
        }
        let code = u32::from(c);
        FORMS
            .iter()
            .find(|(first, count, _)| (*first..first + count).contains(&code))
            .map(|(_, _, letters)| *letters)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a line given as it stands on the page.
    fn read(line: &str, page_is: bool) -> String {
        let pieces: Vec<String> = line.chars().map(String::from).collect();
        let counts = count(pieces.iter().map(String::as_str));
        join(&pieces, is_right_to_left(counts, page_is))
    }

    /// Hebrew stands in capital Latin letters here, so that the order is easy to see.
    fn hebrew(text: &str) -> String {
        text.chars()
            .map(|c| match c {
                'A'..='V' => char::from_u32(0x5d0 + u32::from(c) - u32::from('A')).unwrap(),
                c => c,
            })
            .collect()
    }

    #[test]
    fn lines_are_read_from_their_own_side() {
        for (page, text) in [
            ("plain text (2019)", "plain text (2019)"),
            ("DCBA", "ABCD"),
            ("DC BA", "AB CD"),
            ("2023 - 2019 BA", "AB 2019 - 2023"),
            ("10:30 BA", "AB 10:30"),
            ("12.5% BA", "AB %12.5"),
            ("FE python 3 DC BA", "AB CD python 3 EF"),
            ("FE microsoft excel DC BA", "AB CD microsoft excel EF"),
            ("(CB 3) BA", "AB (3 BC)"),
            // Some PDFs name the bracket that was written, and not the one that is seen.
            (")CB 3( BA", "AB (3 BC)"),
            (".BA", "AB."),
            ("speaks BA and english", "speaks AB and english"),
            ("speaks DC BA and english", "speaks AB CD and english"),
            ("speaks DC 20 BA and english", "speaks AB 20 CD and english"),
            ("speaks BA, 2019", "speaks AB, 2019"),
        ] {
            let in_hebrew = !page.contains("speaks") && !page.contains("plain");
            assert_eq!(read(&hebrew(page), in_hebrew), hebrew(text), "{page}");
        }
        // A Hebrew line with long names in it, on a page in English.
        let line = ") excel microsoft DC python BA";
        let counts = count(hebrew(line).split_inclusive(|_| true));
        assert_eq!(counts, (3, 2));
        // Dates alone follow the page, and so does the order of a range.
        assert_eq!(read("2023 - 2019", true), "2019 - 2023");
        assert_eq!(read("2019 - 2023", false), "2019 - 2023");
        assert_eq!(read("microsoft excel, word", true), "microsoft excel, word");
        assert_eq!(read(&hebrew("DC BA"), false), hebrew("AB CD"));
    }

    #[test]
    fn shapes_become_letters_and_signs_stay_with_theirs() {
        // Beh, alef, and beh again in their shapes, with a lam-alef, from left to right.
        assert_eq!(
            read("\u{fefb}\u{fe91}\u{fe8d}", true),
            "\u{627}\u{628}\u{644}\u{627}"
        );
        // Heh and yeh in shapes that Arabic shares with Persian: alone, and next to a peh.
        assert_eq!(read("\u{fbff}\u{fbaa}", true), "\u{647}\u{64a}");
        assert_eq!(
            read("\u{fb58}\u{fbff}\u{fbaa}", true),
            "\u{647}\u{6cc}\u{67e}"
        );
        // Urdu has both kinds of heh.
        assert_eq!(read("\u{fb66}\u{6be}", true), "\u{6be}\u{679}");
        assert_eq!(read("\u{627}\u{6be}", true), "\u{647}\u{627}");
        // Shin with its dot and vowel, then lamed.
        assert_eq!(
            read("\u{5dc}\u{5e9}\u{5c1}\u{5b8}", true),
            "\u{5e9}\u{5c1}\u{5b8}\u{5dc}"
        );
        for (first, count, _) in FORMS {
            assert!(char::from_u32(first + count - 1).is_some());
        }
        assert!(
            FORMS.is_sorted_by(|a, b| a.0 + a.1 <= b.0),
            "no shape is listed twice"
        );
    }
}
