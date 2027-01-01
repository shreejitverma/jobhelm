//! Builds the tables embedded in this crate from their published sources.
//! It is run by hand when a source is updated, and is not part of the program.
//!
//! ```sh
//! cargo run --release -p jobhelm-sources --example build_data -- directory <career-ops>/employers
//! cargo run --release -p jobhelm-sources --example build_data -- places <geonames>
//! ```
//!
//! `docs/THIRD_PARTY.md` says where to get the sources and what is changed.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;

use flate2::{Compression, GzBuilder};
use jobhelm_sources::Board;
use serde::Deserialize;

#[path = "../src/fold.rs"]
mod fold;
use fold::fold;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["directory", source] => write(
            &data.join("directory.tsv.gz"),
            &directory(Path::new(source))?,
        ),
        ["places", source] => write(&data.join("places.tsv.gz"), &places(Path::new(source))?),
        _ => {
            Err("usage: build_data directory <employers folder> | places <geonames folder>".into())
        }
    }
}

/// Compresses without a timestamp, so the same source gives the same file.
fn write(path: &Path, text: &str) -> Result<()> {
    let mut gzip = GzBuilder::new().write(Vec::new(), Compression::best());
    gzip.write_all(text.as_bytes())?;
    let bytes = gzip.finish()?;
    fs::write(path, &bytes)?;
    println!(
        "{}: {} lines, {} bytes, {} compressed",
        path.display(),
        text.lines().count(),
        text.len(),
        bytes.len()
    );
    Ok(())
}

// The employer directory.

/// The services of the registry that JobHelm reads. Recruitee is left out: its
/// boards stop being public on 10 February 2027.
const SERVICES: [&str; 6] = [
    "ashby",
    "greenhouse",
    "lever",
    "smartrecruiters",
    "teamtailor",
    "workable",
];

#[derive(Deserialize)]
struct Row {
    ats: String,
    board: String,
    name: String,
    #[serde(default)]
    retired: bool,
}

/// One line per board, in order of its key: the key, a tab, and the name.
fn directory(source: &Path) -> Result<String> {
    let mut boards: BTreeMap<String, String> = BTreeMap::new();
    let (mut retired, mut refused) = (0, 0);
    for service in SERVICES {
        for file in fs::read_dir(source.join("boards").join(service))? {
            for line in fs::read_to_string(file?.path())?
                .lines()
                .filter(|line| !line.trim().is_empty())
            {
                let row: Row = serde_json::from_str(line)?;
                if row.retired {
                    retired += 1;
                    continue;
                }
                // `from_url` checks the name and settles its letter case.
                let board = Board::from_url(&format!("{}:{}", row.ats, row.board));
                if let (Some(board), Some(name)) = (board, employer_name(&row.name)) {
                    boards.entry(board.key()).or_insert(name);
                } else {
                    refused += 1;
                    println!("left out: {} {:?} {:?}", row.ats, row.board, row.name);
                }
            }
        }
    }
    println!(
        "{} boards, {retired} retired, {refused} refused",
        boards.len()
    );
    let mut text = String::new();
    for (key, name) in &boards {
        writeln!(text, "{key}\t{name}")?;
    }
    Ok(text)
}

/// A name as plain text, or `None` for one that is not a name. The registry is
/// open to everyone, so a name must not hide characters or carry a link.
fn employer_name(name: &str) -> Option<String> {
    let hidden = |c: char| {
        c.is_control() && !c.is_whitespace()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
    };
    let visible: String = name.chars().filter(|&c| !hidden(c)).collect();
    let clean = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches(['`', '"', ' ', ',', ';', '|']);
    let lower = clean.to_lowercase();
    let linked = lower.contains("://") || lower.contains("www.") || clean.contains(['@', '<', '>']);
    let named = clean.chars().any(char::is_alphanumeric) && clean.chars().count() <= 80;
    (named && !linked).then(|| clean.to_owned())
}

// The places.

/// Countries where smaller towns are kept too, because many postings name them.
const DETAILED: [&str; 8] = ["AU", "CA", "DE", "GB", "IE", "IN", "NZ", "US"];
/// Spellings in other languages are kept for larger cities only.
const KNOWN_ABROAD: u64 = 50_000;

/// Three blocks divided by empty lines: countries, regions, and cities. A city
/// has one line per spelling, in order of the folded spelling.
fn places(source: &Path) -> Result<String> {
    let mut text = String::new();
    for line in fs::read_to_string(source.join("countryInfo.txt"))?
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let fields: Vec<&str> = line.split('\t').collect();
        let [code, iso3, _, _, name, _, _, population, continent, ..] = fields[..] else {
            continue;
        };
        if population != "0" && !code.is_empty() {
            let thousands = population.parse::<u64>()? / 1000;
            writeln!(text, "{code}\t{iso3}\t{name}\t{continent}\t{thousands}")?;
        }
    }
    text.push('\n');
    for line in fs::read_to_string(source.join("admin1CodesASCII.txt"))?.lines() {
        let mut fields = line.split('\t');
        if let (Some((country, code)), Some(name)) = (
            fields.next().and_then(|id| id.split_once('.')),
            fields.next(),
        ) {
            writeln!(text, "{country}\t{code}\t{name}")?;
        }
    }
    text.push('\n');

    let mut cities: BTreeSet<(String, std::cmp::Reverse<u64>, String, String, String)> =
        BTreeSet::new();
    let table = fs::read_to_string(source.join("cities5000.txt"))?;
    for line in table.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [
            _,
            name,
            ascii,
            alternates,
            _,
            _,
            _,
            kind,
            country,
            _,
            region,
            _,
            _,
            _,
            population,
            ..,
        ] = fields[..]
        else {
            return Err("cities5000.txt has an unexpected format".into());
        };
        let population: u64 = population.parse()?;
        let detail = DETAILED.contains(&country);
        let smallest = if detail { 5_000 } else { 15_000 };
        // Former, abandoned, and destroyed places, and small parts of a city.
        let gone = matches!(kind, "PPLH" | "PPLQ" | "PPLW" | "PPLCH");
        if population < smallest || gone || (kind == "PPLX" && !detail && population < 50_000) {
            continue;
        }
        // "Kempten (Allgäu)" is also just Kempten.
        let plain = name.split(" (").next().unwrap_or(name);
        let mut spellings = BTreeSet::from([fold(name), fold(ascii), fold(plain)]);
        if population >= KNOWN_ABROAD {
            let latin = |word: &str| {
                word.chars().all(|c| {
                    !c.is_alphabetic() || c < '\u{250}' || ('\u{1e00}'..='\u{1eff}').contains(&c)
                })
            };
            let real = |word: &&str| {
                word.chars().count() > 3 && word.starts_with(char::is_uppercase) && latin(word)
            };
            spellings.extend(alternates.split(',').filter(real).map(fold));
        }
        spellings.remove("");
        for key in spellings {
            let thousands = (population / 1000).max(1);
            cities.insert((
                key,
                std::cmp::Reverse(thousands),
                country.to_owned(),
                region.to_owned(),
                name.to_owned(),
            ));
        }
    }
    let distinct: HashSet<_> = cities
        .iter()
        .map(|(_, _, country, region, name)| (country, region, name))
        .collect();
    println!("{} cities, {} spellings", distinct.len(), cities.len());
    for (key, std::cmp::Reverse(thousands), country, region, name) in &cities {
        writeln!(text, "{key}\t{country}\t{region}\t{thousands}\t{name}")?;
    }
    Ok(text)
}
