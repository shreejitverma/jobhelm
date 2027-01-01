//! English words, American and British, packed into the program.
//!
//! The list is from the English Speller Database: see `data/COPYRIGHT-ESDB.txt` for its
//! license and `data/make_words.py` for how it was made.

use crate::words::fold;
use flate2::read::ZlibDecoder;
use std::io::Read;
use std::sync::LazyLock;

static PACKED: &[u8] = include_bytes!("../data/words.bin");
/// Words from jobs that the list does not have, and that look like misspellings of others.
static JOB_WORDS: &str = include_str!("../data/job_words.txt");

/// Added to the count of shared letters when a word is an everyday one.
const COMMON: u8 = 32;

/// The words in order, one after the other.
struct Dictionary {
    letters: String,
    /// Where each word starts, and whether it is an everyday one.
    words: Vec<(u32, bool)>,
}

static DICTIONARY: LazyLock<Dictionary> = LazyLock::new(|| {
    let mut packed = Vec::new();
    // The data is fixed, and a test reads it. Were it broken, no word would be questioned.
    if ZlibDecoder::new(PACKED).read_to_end(&mut packed).is_err() {
        packed.clear();
    }
    let mut dictionary = Dictionary {
        letters: String::with_capacity(packed.len() * 3),
        words: Vec::new(),
    };
    let mut word = String::new();
    for entry in packed.chunk_by(|_, next| next.is_ascii_lowercase()) {
        let Some((&head, rest)) = entry.split_first() else {
            continue;
        };
        word.truncate(usize::from(head % COMMON));
        word.extend(rest.iter().copied().map(char::from));
        let start = u32::try_from(dictionary.letters.len()).unwrap_or(u32::MAX);
        dictionary.words.push((start, head >= COMMON));
        dictionary.letters.push_str(&word);
    }
    dictionary
});

impl Dictionary {
    fn word(&self, index: usize) -> &str {
        let start = |index: usize| {
            self.words
                .get(index)
                .and_then(|(start, _)| usize::try_from(*start).ok())
                .unwrap_or(self.letters.len())
        };
        self.letters
            .get(start(index)..start(index + 1))
            .unwrap_or_default()
    }

    /// Whether the word is an everyday one, if it is listed at all.
    fn find(&self, word: &str) -> Option<bool> {
        let (mut low, mut high) = (0, self.words.len());
        while low < high {
            let middle = low.midpoint(high);
            match self.word(middle).cmp(word) {
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Greater => high = middle,
                std::cmp::Ordering::Equal => {
                    return self.words.get(middle).map(|(_, common)| *common);
                }
            }
        }
        None
    }
}

/// True for a word of everyday English.
pub(crate) fn is_common(word: &str) -> bool {
    DICTIONARY.find(word) == Some(true)
}

/// True for a word in the lists, just as it is.
pub(crate) fn is_listed(word: &str) -> bool {
    DICTIONARY.find(word).is_some() || JOB_WORDS.lines().any(|other| other == word)
}

/// True for an English word in any letter case, such as the verb that opens a sentence.
#[must_use]
pub fn is_english_word(word: &str) -> bool {
    is_known(word)
}

/// True for an English word, a word from jobs, or one built from such words in a usual way.
pub(crate) fn is_known(word: &str) -> bool {
    const STARTS: &[&str] = &[
        "anti", "auto", "bi", "bio", "co", "counter", "cyber", "de", "dis", "e", "electro", "ex",
        "extra", "geo", "hydro", "hyper", "in", "inter", "intra", "macro", "mega", "meta", "micro",
        "mid", "mini", "mis", "mono", "multi", "nano", "neuro", "non", "off", "on", "out", "over",
        "photo", "poly", "post", "pre", "pro", "pseudo", "psycho", "re", "semi", "sub", "super",
        "tele", "thermo", "trans", "tri", "ultra", "un", "under", "up",
    ];
    const ENDS: &[&str] = &[
        "able", "bed", "bility", "d", "ed", "er", "ers", "es", "est", "fold", "free", "ful",
        "ible", "ing", "ings", "ise", "ised", "ish", "ising", "ist", "ists", "ize", "ized",
        "izing", "less", "like", "ly", "ness", "r", "rs", "s", "ship", "ware", "wide", "wise",
    ];
    let word = fold(word);
    is_listed(&word)
        || STARTS.iter().any(|start| {
            word.strip_prefix(start)
                .is_some_and(|rest| rest.len() >= 4 && is_listed(rest))
        })
        || ENDS.iter().any(|end| {
            word.strip_suffix(end)
                .is_some_and(|base| base.len() >= 4 && is_common(base))
        })
        || (4..word.len().saturating_sub(3)).any(|at| {
            word.split_at_checked(at)
                .is_some_and(|(first, second)| is_common(first) && is_common(second))
        })
}

/// The everyday word that `word` is one slip away from: a letter missing, added, doubled,
/// changed, or swapped with its neighbour. The first letter is taken as right.
pub(crate) fn near(word: &str) -> Option<String> {
    let letters: Vec<char> = word.chars().collect();
    let build = |parts: [&[char]; 3]| parts.concat().into_iter().collect::<String>();
    let swaps = (1..letters.len().saturating_sub(1)).map(|at| {
        build([
            &letters[..at],
            &[letters[at + 1], letters[at]],
            &letters[at + 2..],
        ])
    });
    let without = |at: usize| build([&letters[..at], &[], &letters[at + 1..]]);
    let (repeated, single): (Vec<usize>, Vec<usize>) =
        (1..letters.len()).partition(|&at| letters[at] == letters[at - 1]);
    let doubled =
        (0..letters.len()).map(|at| build([&letters[..=at], &[letters[at]], &letters[at + 1..]]));
    let additions = (1..=letters.len())
        .flat_map(|at| ('a'..='z').map(move |c| (at, c)))
        .map(|(at, c)| build([&letters[..at], &[c], &letters[at..]]));
    let changes = (1..letters.len())
        .flat_map(|at| ('a'..='z').map(move |c| (at, c)))
        .map(|(at, c)| build([&letters[..at], &[c], &letters[at + 1..]]));
    // The likeliest slips come first.
    swaps
        .chain(doubled)
        .chain(repeated.into_iter().map(without))
        .chain(additions)
        .chain(single.into_iter().map(without))
        .chain(changes)
        .find(|candidate| is_common(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_whole_and_in_order() {
        let count = DICTIONARY.words.len();
        assert!((220_000..230_000).contains(&count), "{count}");
        assert!((1..count).all(|index| DICTIONARY.word(index - 1) < DICTIONARY.word(index)));
        assert!(JOB_WORDS.lines().is_sorted());
    }

    #[test]
    fn knows_both_spellings_and_built_words() {
        for word in [
            "colour",
            "color",
            "organise",
            "organize",
            "Paediatric",
            "pediatric",
            "licence",
            "license",
            "caf\u{e9}",
            "backend",
            "upskilling",
            "reassessed",
            "microcontroller",
            "timetabled",
            "hardworking",
            "rota",
        ] {
            assert!(is_known(word), "{word}");
        }
        // Built words are known by a usual start, a usual end, or two everyday words.
        for word in ["cyberdesign", "kitchenwise", "kitchenmanager"] {
            assert!(!is_listed(word) && is_known(word), "{word}");
        }
        for word in [
            "recieved",
            "managment",
            "custoemr",
            "kitchin",
            "kitchenzzzz",
            "zzzzkitchen",
            "cyberzzzz",
            "zzzzwise",
            "cyberant",
            "antwise",
        ] {
            assert!(!is_known(word), "{word}");
        }
        assert!(is_common("kitchen") && !is_common("cannulation"));
    }

    #[test]
    fn finds_the_word_one_slip_away() {
        for (wrong, right) in [
            ("custoemr", "customer"),
            ("kitchin", "kitchen"),
            ("comunity", "community"),
            ("traiining", "training"),
            ("supervison", "supervision"),
            // A missed double letter is likelier than another missing one, such as "manger".
            ("maner", "manner"),
            // A missing letter is likelier than one too many, such as "stems".
            ("sytems", "systems"),
        ] {
            assert_eq!(near(wrong).as_deref(), Some(right));
        }
        assert_eq!(near("zzzzzz"), None);
        assert_eq!(near(""), None);
    }

    #[test]
    fn english_words_are_known_in_any_case() {
        assert!(
            is_english_word("Led") && is_english_word("Spearheaded") && is_english_word("KITCHEN")
        );
        assert!(!is_english_word("Zappos") && !is_english_word("Kitchin"));
    }
}
