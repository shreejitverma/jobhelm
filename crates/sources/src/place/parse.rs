//! Reads a location as it was written.

use std::collections::HashSet;

use super::gazetteer::{self, City, Region};
use super::{CountryCode, Place, Spot, tables};
use crate::fold::fold;
use crate::text;

/// A city this many times larger than its namesakes is the one meant.
const DOMINANT: u32 = 8;
/// A country's code that is also a region's is read both ways only for
/// countries with more people than this, in thousands.
const LARGE_COUNTRY: u32 = 30_000;
/// A region hides cities elsewhere that share its name below this size, in thousands.
const KNOWN_CITY: u32 = 200;
/// A city this large, in thousands, is meant even when the next part disagrees.
const LARGE_CITY: u32 = 500;

/// One reading of a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    City(City),
    Region(Region),
    Country(CountryCode),
}

impl Reading {
    fn country(self) -> CountryCode {
        match self {
            Self::City(city) => city.country,
            Self::Region(region) => region.country,
            Self::Country(code) => code,
        }
    }

    fn city(self) -> Option<City> {
        if let Self::City(city) = self {
            Some(city)
        } else {
            None
        }
    }

    fn region(self) -> Option<Region> {
        if let Self::Region(region) = self {
            Some(region)
        } else {
            None
        }
    }

    /// True when this lies inside `other`.
    fn is_in(self, other: Self) -> bool {
        match (self, other) {
            (Self::City(city), Self::Region(region)) => {
                (city.country, city.region) == (region.country, region.code)
            }
            (Self::City(_) | Self::Region(_), Self::Country(code)) => self.country() == code,
            _ => false,
        }
    }
}

/// What one part of a location could mean.
enum Part {
    Readings {
        readings: Vec<Reading>,
        is_code: bool,
    },
    Area(&'static tables::Area),
    /// Not a place, such as a street or "Various".
    Unknown,
}

/// Reads a location in the words of the employer.
///
/// Several places, as in "Chicago, London" or "Berlin; Munich", give several
/// spots. A name with more than one likely meaning, such as "Cambridge", gives
/// each of them with `certain: false`. Words that are not places are ignored.
#[must_use]
pub fn place_of(location: &str) -> Place {
    // Some jobs list dozens of cities.
    let location = text::start(location, 2_000);
    let mut place = Place {
        remote: is_remote(location),
        ..Place::default()
    };
    let divided = location.replace(" or ", ";").replace(" oder ", ";");
    let groups = divided.split([';', '/', '|', '\n', '\u{2022}', '\u{b7}', '+']);
    let mut named: Vec<Vec<Reading>> = groups
        .flat_map(|group| read_group(group, &mut place.countries))
        .collect();
    settle(&mut named);
    let mut seen = HashSet::new();
    for readings in named {
        // Two towns of one name in one state are one answer.
        let meanings: HashSet<_> = readings
            .iter()
            .map(|reading| key(&spot(*reading, true)))
            .collect();
        for reading in readings {
            let spot = spot(reading, meanings.len() == 1);
            if seen.insert(key(&spot)) {
                place.spots.push(spot);
            }
        }
    }
    place
        .countries
        .extend(place.spots.iter().map(|spot| spot.country));
    let mut listed = HashSet::new();
    place.countries.retain(|code| listed.insert(*code));
    place
}

fn key(spot: &Spot) -> (Option<&'static str>, Option<&'static str>, CountryCode) {
    (spot.city, spot.region, spot.country)
}

fn is_remote(location: &str) -> bool {
    let words = format!(" {} ", fold(location));
    tables::REMOTE
        .iter()
        .any(|remote| words.contains(&format!(" {remote} ")))
        && !words.contains(" not remote ")
}

fn spot(reading: Reading, certain: bool) -> Spot {
    let (city, region) = match reading {
        Reading::City(city) => (
            Some(city.name),
            gazetteer::region(city.country, city.region),
        ),
        Reading::Region(region) => (None, Some(region)),
        Reading::Country(_) => (None, None),
    };
    Spot {
        city,
        region: region.map(|region| region.name),
        country: reading.country(),
        certain,
    }
}

/// Reads one group of parts that may refer to each other, as "Vienna, VA, USA"
/// do. Each item returned is one place with all its likely meanings.
fn read_group(group: &str, areas: &mut Vec<CountryCode>) -> Vec<Vec<Reading>> {
    let mut named: Vec<(Vec<Reading>, bool)> = Vec::new();
    for part in parts(group) {
        match part {
            Part::Unknown => {}
            Part::Area(area) => areas.extend(members(area)),
            Part::Readings { readings, is_code } => named.push((readings, is_code)),
        }
    }
    // A country at the end, as in "Cork, CO, Ireland", settles what is before it.
    if let Some((last, false)) = named.last()
        && let [country @ Reading::Country(_)] = likely(last.clone())[..]
    {
        named = named
            .into_iter()
            .filter_map(|(readings, is_code)| Some((within(readings, is_code, country)?, is_code)))
            .collect();
    }
    let mut places: Vec<Vec<Reading>> = Vec::new();
    for (readings, is_code) in named {
        match places
            .last_mut()
            .map(|last| (join(last, &readings, is_code), last))
        {
            Some((Joined::Same(both), last)) => *last = both,
            Some((Joined::Ignored, _)) => {}
            Some((Joined::Apart, _)) | None => places.push(readings),
        }
    }
    places.into_iter().map(likely).collect()
}

/// The readings inside a country that the location names. A part with none is
/// dropped, unless it is another country or a large city of one.
fn within(readings: Vec<Reading>, is_code: bool, country: Reading) -> Option<Vec<Reading>> {
    let inside: Vec<Reading> = readings
        .iter()
        .copied()
        .filter(|a| *a == country || a.is_in(country))
        .collect();
    if !inside.is_empty() {
        return Some(inside);
    }
    let other = likely(readings.clone())
        .iter()
        .any(|reading| match reading {
            Reading::Country(_) => true,
            Reading::City(city) => city.thousands >= LARGE_CITY,
            Reading::Region(_) => false,
        });
    (other && !is_code).then_some(readings)
}

/// Lets the clear places settle a code that is both a region's and a country's:
/// in "Georgetown, IN; Indianapolis, IN" the first `IN` is Indiana too.
fn settle(named: &mut [Vec<Reading>]) {
    let clear: HashSet<CountryCode> = named
        .iter()
        .filter(|readings| readings.len() == 1)
        .flatten()
        .map(|reading| reading.country())
        .collect();
    for readings in named.iter_mut().filter(|readings| readings.len() > 1) {
        if readings.iter().all(|reading| reading.city().is_none()) {
            let fitting: Vec<Reading> = readings
                .iter()
                .copied()
                .filter(|reading| clear.contains(&reading.country()))
                .collect();
            if !fitting.is_empty() {
                *readings = fitting;
            }
        }
    }
}

/// How a part relates to the one before it.
enum Joined {
    /// Both describe one place, which these readings fit.
    Same(Vec<Reading>),
    /// The second part is a local code that means something else elsewhere.
    Ignored,
    /// They are two places.
    Apart,
}

fn join(before: &[Reading], after: &[Reading], is_code: bool) -> Joined {
    let fits = |a: &Reading| after.iter().any(|b| a.is_in(*b) || a == b);
    let inside: Vec<Reading> = before.iter().copied().filter(fits).collect();
    if !inside.is_empty() {
        return Joined::Same(inside);
    }
    let Some(city) = before
        .iter()
        .filter_map(|reading| reading.city())
        .max_by_key(|city| city.thousands)
    else {
        // "US, California" and "Germany - Berlin" go from large to small.
        let fits = |b: &Reading| before.iter().any(|a| b.is_in(*a));
        let inside: Vec<Reading> = after.iter().copied().filter(fits).collect();
        return if inside.is_empty() {
            Joined::Apart
        } else {
            Joined::Same(inside)
        };
    };
    // "New York, Buffalo" and "London, Germany" are two places each.
    if !is_code
        && !likely(after.to_vec())
            .iter()
            .all(|reading| matches!(reading, Reading::Region(_)))
    {
        return Joined::Apart;
    }
    let abroad = after
        .iter()
        .all(|reading| reading.country() != city.country);
    if city.thousands < LARGE_CITY || (!is_code && abroad) {
        // "Halifax, NC" and "Berlin, Pennsylvania" are towns too small for the table.
        Joined::Same(after.to_vec())
    } else if !abroad {
        // "San Francisco, NY" is a list.
        Joined::Apart
    } else if after
        .iter()
        .any(|reading| matches!(reading, Reading::Region(_)))
    {
        // "Manchester, PA" is a small town, and "Milano, MI" is a large city.
        Joined::Same(before.iter().chain(after).copied().collect())
    } else {
        // "Mumbai, MH" has a code of its own country.
        Joined::Ignored
    }
}

/// Drops the meanings that hardly anyone would intend.
fn likely(readings: Vec<Reading>) -> Vec<Reading> {
    let cities = || readings.iter().filter_map(|reading| reading.city());
    let regions = || readings.iter().filter_map(|reading| reading.region());
    let people =
        |code: CountryCode| gazetteer::country(code).map_or(0, |country| country.thousands);
    let largest = cities().map(|city| city.thousands).max().unwrap_or(0);
    let largest_own = cities()
        .filter(|city| city.own_name)
        .map(|city| city.thousands)
        .max()
        .unwrap_or(0);
    let most_people = regions()
        .map(|region| people(region.country))
        .max()
        .unwrap_or(0);
    let is_country = |code: CountryCode| readings.contains(&Reading::Country(code));
    let any_country = readings
        .iter()
        .any(|reading| matches!(reading, Reading::Country(_)));

    let keep = |reading: &Reading| match *reading {
        Reading::Country(_) => true,
        // "Florida" is the state, not a town of that name in Uruguay, and
        // "New York" is the city, which keeps its state as its region.
        Reading::Region(region) => {
            let is_city = cities().any(|city| {
                city.country == region.country
                    && (city.thousands >= KNOWN_CITY || Reading::City(city).is_in(*reading))
                    && (city.own_name || city.thousands >= LARGE_CITY)
            });
            // Nor is "Manchester" the one in Jamaica.
            let hidden = largest_own >= LARGE_CITY && people(region.country) < LARGE_COUNTRY;
            !is_city
                && !hidden
                && !is_country(region.country)
                && people(region.country).saturating_mul(DOMINANT) >= most_people
        }
        Reading::City(city) => {
            // An old or foreign name counts only when nothing else has that name.
            let named = city.own_name
                || ((most_people == 0 || city.thousands >= LARGE_CITY)
                    && largest_own.saturating_mul(DOMINANT) <= city.thousands);
            let elsewhere = regions().any(|region| !reading.is_in(Reading::Region(region)));
            named
                && !any_country
                && city.thousands.saturating_mul(DOMINANT) >= largest
                && (!elsewhere || city.thousands >= KNOWN_CITY)
        }
    };
    let mut kept: Vec<Reading> = Vec::new();
    for reading in readings.iter().filter(|reading| keep(reading)) {
        if !kept.contains(reading) {
            kept.push(*reading);
        }
    }
    // Two rules can each drop the other's reading. Then all of them stay.
    if kept.is_empty() { readings } else { kept }
}

/// Splits a group at commas, brackets, colons, and spaced dashes.
fn parts(group: &str) -> Vec<Part> {
    let divided = group
        .replace(" - ", ",")
        .replace([':', '(', ')', '[', ']', '\u{2013}', '\u{2014}'], ",");
    divided
        .split(',')
        .flat_map(|part| read_part(part.trim()))
        .collect()
}

/// A word that surrounds a place's name. `IN` and `OR` are states, unlike "in" and "or".
fn is_around(word: &str) -> bool {
    let folded = fold(word);
    (folded.is_empty() || tables::AROUND.contains(&folded.as_str()))
        && regions_coded(word).next().is_none()
}

/// Reads one part, trying the whole of it first and then its pieces.
fn read_part(part: &str) -> Vec<Part> {
    if part.is_empty() {
        return Vec::new();
    }
    // "Police" and "Central" are also towns, but not in a job's location.
    if !is_around(part)
        && let Some(found) = look_up(part)
    {
        return vec![found];
    }
    // "10115 Berlin", "Greater London Area", "Remote US".
    let words: Vec<&str> = part
        .split_whitespace()
        .filter(|word| !word.contains(|c: char| c.is_ascii_digit()))
        .collect();
    let is_noise = |word: &&str| is_around(word) || tables::REMOTE.contains(&fold(word).as_str());
    let first = words
        .iter()
        .position(|word| !is_noise(word))
        .unwrap_or(words.len());
    let last = words
        .iter()
        .rposition(|word| !is_noise(word))
        .map_or(first, |last| last + 1);
    let words = &words[first..last];
    if words.is_empty() {
        return Vec::new();
    }
    let trimmed = words.join(" ");
    if trimmed != part
        && let Some(found) = look_up(&trimmed)
    {
        return vec![found];
    }
    // "Berlin & Munich" and "London and Paris" are two places each.
    // "US-CA-San Jose" starts with a country; "Oldbury-on-Severn" is a name.
    let from_country = trimmed
        .split_once('-')
        .is_some_and(|(first, _)| is_country(first));
    for divider in [" & ", " and ", " und ", " et ", "-"] {
        if trimmed.contains(divider) && (divider != "-" || from_country) {
            let pieces: Vec<Part> = trimmed
                .split(divider)
                .flat_map(|piece| read_part(piece.trim()))
                .collect();
            if pieces.iter().any(|piece| !matches!(piece, Part::Unknown)) {
                return pieces;
            }
        }
    }
    // "Austin TX", "Leeds United Kingdom".
    let larger = |part: &Part| matches!(part, Part::Readings { readings, .. } if readings.iter().any(|reading| reading.city().is_none()));
    for split in (1..words.len()).rev().take(3) {
        let (town, rest) = words.split_at(split);
        if let (Some(town), Some(rest)) = (
            look_up(&town.join(" ")),
            look_up(&rest.join(" ")).filter(larger),
        ) {
            return vec![town, rest];
        }
    }
    vec![Part::Unknown]
}

fn is_country(name: &str) -> bool {
    let folded = fold(name);
    gazetteer::country_named(&folded).is_some()
        || tables::COUNTRIES.iter().any(|(from, _)| *from == folded)
}

/// Everything a name or code can mean.
fn look_up(name: &str) -> Option<Part> {
    let folded = fold(name);
    let folded = folded.as_str();
    if folded.is_empty() {
        return None;
    }
    if let Some(area) = tables::AREAS
        .iter()
        .find(|area| area.names.contains(&folded))
    {
        return Some(Part::Area(area));
    }
    let code = name.replace('.', "");
    let is_code = (2..=3).contains(&code.len()) && code.chars().all(|c| c.is_ascii_uppercase());
    let mut readings = Vec::new();
    if is_code {
        readings.extend(regions_coded(&code).map(Reading::Region));
        if let Some(country) = CountryCode::new(&code).and_then(gazetteer::country) {
            // "GA" is Georgia far more often than Gabon.
            if readings.is_empty() || country.thousands > LARGE_COUNTRY {
                readings.push(Reading::Country(country.code));
            }
        }
    }
    let other = tables::COUNTRIES
        .iter()
        .find(|(from, _)| *from == folded)
        .and_then(|(_, to)| CountryCode::new(to));
    // Three letters are a country's code only in capitals: "can", "per".
    let by_name = gazetteer::country_named(folded).filter(|_| folded.len() > 3 || is_code);
    readings.extend(other.or(by_name).map(Reading::Country));
    readings.extend(
        tables::REGIONS
            .iter()
            .filter(|(from, ..)| *from == folded)
            .filter_map(|(_, country, code)| gazetteer::region(CountryCode::new(country)?, code))
            .chain(gazetteer::regions_named(folded).iter().copied())
            .map(Reading::Region),
    );
    if folded.chars().count() > 2 {
        readings.extend(
            gazetteer::cities_named(folded)
                .into_iter()
                .map(Reading::City),
        );
        let other_names = tables::CITIES.iter().filter(|(from, _)| *from == folded);
        readings.extend(
            other_names
                .flat_map(|(_, name)| gazetteer::cities_named(name))
                .map(Reading::City),
        );
    }
    // "US" and "UK" are words of their own, never a local code.
    let is_code = is_code && other.is_none();
    (!readings.is_empty()).then_some(Part::Readings { readings, is_code })
}

/// Regions with this postal code.
fn regions_coded(code: &str) -> impl Iterator<Item = Region> {
    let state = CountryCode::new("US").and_then(|us| gazetteer::region(us, code));
    let others = tables::REGION_CODES
        .iter()
        .filter(move |(from, ..)| *from == code);
    state.into_iter().chain(
        others.filter_map(|(_, country, code)| gazetteer::region(CountryCode::new(country)?, code)),
    )
}

fn members(area: &'static tables::Area) -> Vec<CountryCode> {
    let mut codes: Vec<CountryCode> = gazetteer::countries()
        .filter(|country| area.continents.contains(&country.continent))
        .map(|country| country.code)
        .chain(
            area.countries
                .iter()
                .filter_map(|code| CountryCode::new(code)),
        )
        .collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}
