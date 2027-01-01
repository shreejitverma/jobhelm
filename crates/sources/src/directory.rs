//! Finds an employer's board by name, among many thousands.
//!
//! The names come from a public registry that anyone can add to (see
//! `docs/THIRD_PARTY.md`). They are plain text to show, and nothing more.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::fold::fold;
use crate::{Board, CatalogEntry, catalog, data};

static TABLE: LazyLock<String> =
    LazyLock::new(|| data::unpack(include_bytes!("../data/directory.tsv.gz")));

static DIRECTORY: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut curated: HashMap<String, &'static CatalogEntry> = catalog()
        .iter()
        .map(|entry| (entry.board.key(), entry))
        .collect();
    let mut entries: Vec<Entry> = TABLE
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(key, name)| match curated.remove(key) {
            Some(known) => Entry::new(known.company, Source::Curated(known)),
            None => Entry::new(name, Source::Registry(key)),
        })
        .collect();
    entries.extend(
        curated
            .into_values()
            .map(|known| Entry::new(known.company, Source::Curated(known))),
    );
    entries
});

enum Source {
    Curated(&'static CatalogEntry),
    /// The board's key.
    Registry(&'static str),
}

struct Entry {
    name: &'static str,
    source: Source,
    /// The folded name.
    words: String,
    /// The folded name without spaces, so "Vox media" finds "Voxmedia".
    joined: String,
}

impl Entry {
    fn new(name: &'static str, source: Source) -> Self {
        let words = words_of(name);
        Self {
            name,
            source,
            joined: words.replace(' ', ""),
            words,
        }
    }

    fn found(&self) -> Option<CatalogEntry> {
        match self.source {
            Source::Curated(entry) => Some(entry.clone()),
            Source::Registry(key) => Some(CatalogEntry {
                company: self.name,
                board: Board::from_key(key)?,
                fields: &[],
                countries: Vec::new(),
            }),
        }
    }
}

/// The folded words, without "and": people write it for "&" and the other way round.
fn words_of(name: &str) -> String {
    let folded = fold(name);
    if !folded.contains("and") {
        return folded;
    }
    folded
        .split(' ')
        .filter(|word| *word != "and")
        .collect::<Vec<_>>()
        .join(" ")
}

/// How well a name fits, best first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Exact,
    /// The name starts with the query.
    Start,
    /// Every word of the query starts a word of the name.
    Words,
    /// The query is somewhere inside the name.
    Inside,
    /// Like `Words`, but for a few wrong letters.
    Typo,
}

/// Employers whose name matches, best first: exact matches, then names that
/// start with the query, then other matches, then likely misspellings.
///
/// Case, accents, spaces, and punctuation do not matter. Employers in
/// [`catalog`] come before others that match equally well, and only they have
/// `fields` and `countries`. An empty query finds nothing.
///
/// A board may have closed since the list was made. Reading it then fails with
/// [`SourceError::NotFound`](crate::SourceError::NotFound).
#[must_use]
pub fn search_directory(query: &str, limit: usize) -> Vec<CatalogEntry> {
    let words = words_of(crate::text::start(query, 100));
    let joined = words.replace(' ', "");
    if joined.is_empty() || limit == 0 {
        return Vec::new();
    }
    let words: Vec<&str> = words.split(' ').collect();
    let mut found: Vec<(Fit, &Entry)> = DIRECTORY
        .iter()
        .filter_map(|entry| Some((fit(entry, &words, &joined)?, entry)))
        .collect();
    if found.len() < limit {
        let close = DIRECTORY.iter().filter(|entry| {
            fit(entry, &words, &joined).is_none() && is_close(entry, &words, &joined)
        });
        found.extend(close.map(|entry| (Fit::Typo, entry)));
    }
    found.sort_by_key(|(fit, entry)| {
        (
            *fit,
            matches!(entry.source, Source::Registry(_)),
            entry.joined.len(),
            entry.words.as_str(),
        )
    });
    found
        .into_iter()
        .filter_map(|(_, entry)| entry.found())
        .take(limit)
        .collect()
}

fn fit(entry: &Entry, words: &[&str], joined: &str) -> Option<Fit> {
    if entry.joined == joined {
        Some(Fit::Exact)
    } else if entry.joined.starts_with(joined) {
        Some(Fit::Start)
    } else if words
        .iter()
        .all(|word| entry.words.split(' ').any(|name| name.starts_with(word)))
    {
        Some(Fit::Words)
    } else if joined.len() > 3 && entry.joined.contains(joined) {
        Some(Fit::Inside)
    } else {
        None
    }
}

fn is_close(entry: &Entry, words: &[&str], joined: &str) -> bool {
    starts_nearly(&entry.joined, joined)
        || words
            .iter()
            .all(|word| entry.words.split(' ').any(|name| starts_nearly(name, word)))
}

/// True when `name` starts with `query` but for one wrong, missing, extra, or
/// swapped letter, or two in a long word. Short words must be right.
fn starts_nearly(name: &str, query: &str) -> bool {
    const LONGEST: usize = 40;
    let (name, query) = (name.as_bytes(), query.as_bytes());
    let allowed = match query.len() {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    };
    if query.len() > LONGEST || name.len() + allowed < query.len() {
        return false;
    }
    if allowed == 0 {
        return name.starts_with(query);
    }
    // Edit distance with swaps, one row for each letter of the query. Only the
    // part of the name that could still match is compared.
    let name = &name[..name.len().min(query.len() + allowed)];
    let width = name.len() + 1;
    let mut rows = [[0_usize; LONGEST + 4]; 3];
    for (j, cell) in rows[0][..width].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=query.len() {
        let (now, last, before) = (i % 3, (i + 2) % 3, (i + 1) % 3);
        rows[now][0] = i;
        for j in 1..width {
            let wrong = usize::from(query[i - 1] != name[j - 1]);
            let mut cost = (rows[last][j - 1] + wrong)
                .min(rows[last][j] + 1)
                .min(rows[now][j - 1] + 1);
            if i > 1 && j > 1 && query[i - 1] == name[j - 2] && query[i - 2] == name[j - 1] {
                cost = cost.min(rows[before][j - 2] + 1);
            }
            rows[now][j] = cost;
        }
        if rows[now][..width]
            .iter()
            .min()
            .is_none_or(|best| *best > allowed)
        {
            return false;
        }
    }
    rows[query.len() % 3][..width]
        .iter()
        .min()
        .is_some_and(|best| *best <= allowed)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn names(query: &str) -> Vec<&'static str> {
        search_directory(query, 10)
            .into_iter()
            .map(|entry| entry.company)
            .collect()
    }

    #[test]
    fn the_whole_table_is_usable() {
        assert!(DIRECTORY.len() > 25_000, "{}", DIRECTORY.len());
        let mut keys = HashSet::new();
        for entry in DIRECTORY.iter() {
            let found = entry.found().expect("every key leads to a board");
            assert!(
                keys.insert(found.board.key()),
                "{} is listed twice",
                found.board
            );
            assert!(!found.board.is_feed() && !matches!(found.board, Board::Recruitee { .. }));
            assert_eq!(
                entry.name,
                crate::text::one_line(entry.name),
                "names hold no hidden characters"
            );
            assert!(entry.name.chars().count() <= 80 && !entry.joined.is_empty());
        }
    }

    #[test]
    fn an_employer_is_found_however_it_is_typed() {
        for (query, want) in [
            ("The New York Times", "The New York Times"),
            ("new york times", "The New York Times"),
            ("THE NEW-YORK TIMES!", "The New York Times"),
            ("turner townsend", "Turner & Townsend"),
            ("turner and townsend", "Turner & Townsend"),
            ("h&m", "H&M Group"),
            ("maven clinc", "Maven Clinic"),
            ("mavne clinic", "Maven Clinic"),
            ("duolnigo", "Duolingo"),
            ("vox media", "Vox Media"),
            ("voxmedia", "Vox Media"),
            ("pittsburg post gazette", "Pittsburgh Post-Gazette"),
            ("wandle housing", "Wandle Housing Association Limited."),
        ] {
            assert!(names(query).contains(&want), "{query}: {:?}", names(query));
        }
    }

    #[test]
    fn better_matches_come_first() {
        assert_eq!(names("wise")[0], "Wise");
        assert_eq!(names("linear")[0], "Linear");
        assert_eq!(names("khan")[0], "Khan Academy");
        let found = names("monzo");
        assert_eq!(found[0], "Monzo");
        assert_eq!(search_directory("a", 7).len(), 7);
    }

    #[test]
    fn nonsense_finds_nothing_and_does_no_harm() {
        for query in [
            "",
            "   ",
            "!!!",
            "\u{202e}",
            "qqqqzzzzxxxx",
            &"z".repeat(10_000),
        ] {
            assert_eq!(names(query), [""; 0], "{query}");
        }
        assert_eq!(search_directory("wise", 0).len(), 0);
    }

    #[test]
    fn small_mistakes_are_forgiven_only_in_longer_words() {
        assert!(starts_nearly("carpenter", "carpnter"));
        assert!(starts_nearly("carpenter", "capr"));
        assert!(starts_nearly("carpenter", "karpentr"));
        assert!(!starts_nearly("carpenter", "xarpntr"));
        assert!(!starts_nearly("ibm", "ibn"));
        assert!(!starts_nearly("bank", "tank you"));
        assert!(!starts_nearly("", "abcd"));
    }

    /// Measured in a release build; a debug build is many times slower.
    #[test]
    #[ignore = "measures time; run with --release"]
    fn search_is_fast() {
        let start = std::time::Instant::now();
        assert_ne!(search_directory("bank", 20).len(), 0);
        eprintln!("first search, table included: {:?}", start.elapsed());
        for query in [
            "a",
            "care",
            "new york times",
            "duolnigo",
            "qqqqzzzz",
            "international hospital group",
        ] {
            let start = std::time::Instant::now();
            let found = (0..20).map(|_| search_directory(query, 20).len()).max();
            let each = start.elapsed() / 20;
            eprintln!("{query:?}: {found:?} in {each:?}");
            assert!(each < std::time::Duration::from_millis(20));
        }
    }
}
