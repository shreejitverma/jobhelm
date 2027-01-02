//! The embedded table of countries, regions, and cities.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use super::{CountryCode, Reach};
use crate::data;
use crate::fold::fold;

static TABLE: LazyLock<String> =
    LazyLock::new(|| data::unpack(include_bytes!("../../data/places.tsv.gz")));
static GAZETTEER: LazyLock<Gazetteer> = LazyLock::new(|| Gazetteer::read(&TABLE));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Country {
    pub(super) code: CountryCode,
    pub(super) name: &'static str,
    /// The continent's code in GeoNames, such as `EU`.
    pub(super) continent: &'static str,
    /// Inhabitants, in thousands.
    pub(super) thousands: u32,
}

/// A state, province, or other first division of a country.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Region {
    pub(super) country: CountryCode,
    /// Its code in GeoNames, which is the postal code only in some countries.
    pub(super) code: &'static str,
    pub(super) name: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct City {
    pub(super) name: &'static str,
    pub(super) country: CountryCode,
    pub(super) region: &'static str,
    /// Inhabitants, in thousands.
    pub(super) thousands: u32,
    /// Found by its own name, not by an old or foreign one.
    pub(super) own_name: bool,
    /// The county or other area that the location names with it.
    pub(super) area: Option<&'static str>,
    /// The part of the city that the location names.
    pub(super) district: Option<&'static str>,
    pub(super) reach: Reach,
}

/// Words for a region that people leave out.
const KINDS: [&str; 9] = [
    "state",
    "region",
    "province",
    "county",
    "department",
    "prefecture",
    "governorate",
    "district",
    "canton",
];
/// Words of which regions of Botswana, Cameroon, and others make their whole name.
/// Alone they say nothing.
const DIRECTIONS: [&str; 14] = [
    "north",
    "south",
    "east",
    "west",
    "northern",
    "southern",
    "eastern",
    "western",
    "northeast",
    "northwest",
    "southeast",
    "southwest",
    "central",
    "centre",
];

/// A folded name with "st" for "saint" and "sankt", which people write either way.
pub(super) fn short_saint(folded: &str) -> String {
    let short = |word| match word {
        "saint" | "sankt" => "st",
        "sainte" => "ste",
        word => word,
    };
    folded
        .split(' ')
        .map(short)
        .collect::<Vec<&str>>()
        .join(" ")
}

/// A name from [`short_saint`] in each of the ways it can be in the table.
fn spellings(short: &str) -> Vec<String> {
    let with = |saint: &str, sainte: &str| {
        let long = |word| match word {
            "st" => saint.to_owned(),
            "ste" => sainte.to_owned(),
            word => word.to_owned(),
        };
        short.split(' ').map(long).collect::<Vec<_>>().join(" ")
    };
    let mut all = vec![
        short.to_owned(),
        with("saint", "sainte"),
        with("sankt", "ste"),
    ];
    all.dedup();
    all
}

struct Gazetteer {
    countries: HashMap<CountryCode, Country>,
    /// By folded name and by three-letter code.
    country_names: HashMap<String, CountryCode>,
    regions: HashMap<(CountryCode, &'static str), Region>,
    region_names: HashMap<String, Vec<Region>>,
    /// One line per spelling, in order of the spelling.
    cities: Vec<&'static str>,
}

impl Gazetteer {
    fn read(table: &'static str) -> Self {
        let mut blocks = table.split("\n\n");
        let mut block = || blocks.next().unwrap_or_default().lines();
        let mut gazetteer = Self {
            countries: HashMap::new(),
            country_names: HashMap::new(),
            regions: HashMap::new(),
            region_names: HashMap::new(),
            cities: Vec::new(),
        };
        for line in block() {
            let mut fields = line.split('\t');
            let mut next = || fields.next().unwrap_or_default();
            let (code, three, name, continent) = (next(), next(), next(), next());
            let Some(code) = CountryCode::shaped(code) else {
                continue;
            };
            let country = Country {
                code,
                name,
                continent,
                thousands: next().parse().unwrap_or(0),
            };
            gazetteer.countries.insert(code, country);
            gazetteer
                .country_names
                .insert(short_saint(&fold(name)), code);
            gazetteer.country_names.insert(three.to_lowercase(), code);
        }
        for line in block() {
            let mut fields = line.split('\t');
            let mut next = || fields.next().unwrap_or_default();
            let (country, code, name) = (next(), next(), next());
            let Some(country) = CountryCode::shaped(country) else {
                continue;
            };
            let region = Region {
                country,
                code,
                name,
            };
            gazetteer.regions.insert((country, code), region);
            let folded = fold(name);
            // "State of Berlin" and "Lima region" are also just Berlin and Lima, but
            // Columbia is not the district.
            let kinds = KINDS
                .iter()
                .filter(|_| (country.as_str(), code) != ("US", "DC"));
            let plain = kinds.into_iter().find_map(|kind| {
                let rest = folded
                    .strip_prefix(&format!("{kind} of "))
                    .or_else(|| folded.strip_suffix(&format!(" {kind}")));
                rest.map(str::to_owned)
            });
            for name in [Some(folded), plain]
                .into_iter()
                .flatten()
                .filter(|name| !name.split(' ').all(|word| DIRECTIONS.contains(&word)))
            {
                let name = short_saint(&name);
                gazetteer.region_names.entry(name).or_default().push(region);
            }
        }
        gazetteer.cities = block().collect();
        gazetteer
    }
}

pub(super) fn country(code: CountryCode) -> Option<Country> {
    GAZETTEER.countries.get(&code).copied()
}

pub(super) fn countries() -> impl Iterator<Item = Country> {
    GAZETTEER.countries.values().copied()
}

/// A country by its folded English name or lower-case three-letter code.
pub(super) fn country_named(folded: &str) -> Option<CountryCode> {
    GAZETTEER.country_names.get(&short_saint(folded)).copied()
}

pub(super) fn region(country: CountryCode, code: &str) -> Option<Region> {
    GAZETTEER.regions.get(&(country, code)).copied()
}

pub(super) fn regions_named(folded: &str) -> &'static [Region] {
    GAZETTEER
        .region_names
        .get(&short_saint(folded))
        .map_or(&[], Vec::as_slice)
}

/// The name, country, and size of every city, for tests.
#[cfg(test)]
pub(super) fn all_cities() -> impl Iterator<Item = (&'static str, CountryCode, u32)> {
    GAZETTEER.cities.iter().filter_map(|line| {
        let fields: Vec<&str> = line.split('\t').collect();
        let country = CountryCode::shaped(fields[1])?;
        Some((fields[4], country, fields[3].parse().ok()?))
    })
}

/// The lines of the table with this spelling.
fn lines_of(spelling: &str) -> Vec<&'static str> {
    let cities = &GAZETTEER.cities;
    let key = |line: &str| line.split('\t').next().unwrap_or_default().cmp(spelling);
    let start = cities.partition_point(|line| key(line).is_lt());
    let same = cities[start..].iter().take_while(|line| key(line).is_eq());
    same.copied().collect()
}

/// Every city with this folded spelling.
pub(super) fn cities_named(folded: &str) -> Vec<City> {
    let folded = short_saint(folded);
    let mut lines: Vec<&str> = spellings(&folded)
        .iter()
        .flat_map(|name| lines_of(name))
        .collect();
    let mut seen = HashSet::new();
    lines.retain(|line| seen.insert(line.split_once('\t').map(|(_, city)| city)));
    let mut found: Vec<City> = lines
        .into_iter()
        .filter_map(|line| {
            let mut fields = line.split('\t').skip(1);
            let mut next = || fields.next().unwrap_or_default();
            let (country, region, thousands, name) = (next(), next(), next(), next());
            let (country, thousands) = (CountryCode::shaped(country)?, thousands.parse().ok()?);
            Some(City {
                name,
                country,
                region,
                thousands,
                own_name: short_saint(&fold(name)) == folded,
                area: None,
                district: None,
                reach: Reach::City,
            })
        })
        .collect();
    // "New York" is New York City, but "Lexington" is not Lexington-Fayette
    // where there is a Lexington too.
    let longer: Vec<usize> = (0..found.len())
        .filter(|&i| {
            let namesake = |other: &City| {
                other.own_name
                    && (other.country, other.region) == (found[i].country, found[i].region)
            };
            short_saint(&fold(found[i].name)).starts_with(&format!("{folded} "))
                && !found.iter().any(namesake)
        })
        .collect();
    for i in longer {
        found[i].own_name = true;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_table_is_usable() {
        assert!(GAZETTEER.countries.len() > 240 && GAZETTEER.regions.len() > 3_000);
        assert!(GAZETTEER.cities.len() > 70_000);
        assert!(
            GAZETTEER
                .cities
                .is_sorted_by_key(|line| line.split('\t').next())
        );
        for line in &GAZETTEER.cities {
            let folded = line.split('\t').next().unwrap();
            assert_eq!(
                fold(folded),
                folded,
                "keys are folded as they are looked up"
            );
        }
        assert!(
            cities_named("bengaluru")
                .iter()
                .any(|city| city.thousands > 5_000)
        );
        assert_eq!(cities_named("zzzz"), []);
    }
}
