//! Reads a location as it was written.

use std::collections::HashSet;

use super::gazetteer::{self, City, Region};
use super::{CountryCode, Place, Spot, tables};
use crate::fold::fold;
use crate::text;

/// A city this many times larger than its namesakes is the one meant.
const DOMINANT: u32 = 8;
/// "Northern Virginia" is a part of Virginia, but "South Tyrol" is not a part of
/// Tyrol. Only regions of countries with more people than this, in thousands, are
/// found by the name that is left after a word such as "northern".
const LARGE_COUNTRY: u32 = 30_000;
/// A large city hides regions of its name in countries with fewer people than
/// this, in thousands.
const SMALL_COUNTRY: u32 = 10_000;
/// A region hides cities elsewhere that share its name below this size, in
/// thousands. A larger city stays when the next part means another country.
const KNOWN_CITY: u32 = 200;
/// A city this large, in thousands, is meant even when the next part disagrees.
const LARGE_CITY: u32 = 500;

/// One reading of a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    City(City),
    Region(Region),
    /// A county or another area inside a region.
    Part(Region, &'static str),
    Country(CountryCode),
}

impl Reading {
    fn country(self) -> CountryCode {
        match self {
            Self::City(city) => city.country,
            Self::Region(region) | Self::Part(region, _) => region.country,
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
            (Self::City(city), Self::Region(region) | Self::Part(region, _)) => {
                (city.country, city.region) == (region.country, region.code)
            }
            (Self::Part(part, _), Self::Region(region)) => part == region,
            (Self::City(_) | Self::Region(_) | Self::Part(..), Self::Country(code)) => {
                self.country() == code
            }
            _ => false,
        }
    }

    /// This as the part of a location that `larger` follows, if both can be one place.
    fn inside(self, larger: Self) -> Option<Self> {
        if self != larger && !self.is_in(larger) {
            return None;
        }
        Some(match (self, larger) {
            (Self::City(city), Self::Part(_, name)) => Self::City(City {
                area: Some(name),
                ..city
            }),
            _ => self,
        })
    }
}

/// What one part of a location could mean.
enum Part {
    Named(Named),
    /// A code that is also the name of a time zone, as in "Remote (EST)".
    TimeZone(Named),
    Area(&'static tables::Area),
    /// Not a place, such as a street or "Various".
    Unknown,
}

/// Everything that one part of a location can mean.
#[derive(Debug, Clone)]
struct Named {
    readings: Vec<Reading>,
    is_code: bool,
    /// Only a side of it was named, as in "East Berlin".
    is_side: bool,
    /// The part after it has settled which readings are left.
    is_settled: bool,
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
        .flat_map(|group| read_group(group, place.remote, &mut place.countries))
        .collect();
    settle(&mut named);
    let mut seen = HashSet::new();
    for readings in named {
        // Two towns of one name in one state are one answer.
        let meanings: HashSet<Spot> = readings.iter().map(|one| spot(*one, true)).collect();
        for reading in readings {
            if seen.insert(spot(reading, true)) {
                place.spots.push(spot(reading, meanings.len() == 1));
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

fn is_remote(location: &str) -> bool {
    let words = format!(" {} ", fold(location));
    tables::REMOTE
        .iter()
        .any(|remote| words.contains(&format!(" {remote} ")))
        && !words.contains(" not remote ")
}

fn spot(reading: Reading, certain: bool) -> Spot {
    let (city, area, region) = match reading {
        Reading::City(city) => (
            Some(city.name),
            city.area,
            gazetteer::region(city.country, city.region),
        ),
        Reading::Region(region) => (None, None, Some(region)),
        Reading::Part(region, name) => (None, Some(name), Some(region)),
        Reading::Country(_) => (None, None, None),
    };
    Spot {
        city,
        area,
        region: region.map(|region| region.name),
        country: reading.country(),
        certain,
    }
}

/// Reads one group of parts that may refer to each other, as "Vienna, VA, USA"
/// do. Each item returned is one place with all its likely meanings.
fn read_group(group: &str, remote: bool, areas: &mut Vec<CountryCode>) -> Vec<Vec<Reading>> {
    let parts = parts(group);
    let american = |reading: &Reading| matches!(reading.country().as_str(), "US" | "CA");
    let is_abroad = parts
        .iter()
        .any(|part| matches!(part, Part::Named(named) if !named.readings.iter().any(american)));
    let mut named: Vec<Named> = Vec::new();
    for part in parts {
        match part {
            Part::TimeZone(_) if remote && !is_abroad => {}
            Part::Unknown => {}
            Part::Area(area) => areas.extend(members(area)),
            Part::Named(part) | Part::TimeZone(part) => named.push(part),
        }
    }
    // A country at the end, as in "Cork, CO, Ireland", settles what is before it.
    if let Some(last) = named.last()
        && !last.is_code
        && let [country @ Reading::Country(_)] = likely(last.readings.clone())[..]
    {
        named = named
            .into_iter()
            .filter_map(|part| within(part, country))
            .collect();
    }
    let mut places: Vec<Named> = Vec::new();
    for part in named {
        match places.last_mut().map(|last| (join(last, &part), last)) {
            Some((Joined::Same(both), last)) => {
                last.readings = both;
                last.is_settled = false;
            }
            Some((Joined::Settled(both), last)) => {
                last.readings = both;
                last.is_settled = true;
            }
            Some((Joined::Ignored, _)) => {}
            Some((Joined::Apart, _)) | None => places.push(part),
        }
    }
    places
        .into_iter()
        .map(|place| {
            if place.is_settled {
                place.readings
            } else {
                likely(place.readings)
            }
        })
        .collect()
}

/// The readings inside a country that the location names. A part with none is
/// dropped, unless it is another country or a large city of one.
fn within(part: Named, country: Reading) -> Option<Named> {
    let inside: Vec<Reading> = part
        .readings
        .iter()
        .copied()
        .filter(|a| *a == country || a.is_in(country))
        .collect();
    if !inside.is_empty() {
        return Some(Named {
            readings: inside,
            ..part
        });
    }
    let other = likely(part.readings.clone())
        .iter()
        .any(|reading| match reading {
            Reading::Country(_) => true,
            Reading::City(city) => city.thousands >= LARGE_CITY,
            Reading::Region(_) | Reading::Part(..) => false,
        });
    (other && !part.is_code).then_some(part)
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
    /// Like `Same`, and each of these readings is likely.
    Settled(Vec<Reading>),
    /// The second part is a local code that means something else elsewhere.
    Ignored,
    /// They are two places.
    Apart,
}

fn join(before: &Named, after: &Named) -> Joined {
    let inside = |larger: &[Reading]| -> Vec<Reading> {
        let fits = |one: &Reading| larger.iter().find_map(|larger| one.inside(*larger));
        before.readings.iter().filter_map(fits).collect()
    };
    let fitting = inside(&after.readings);
    if !fitting.is_empty() {
        return if after.is_code {
            Joined::Settled(in_each_country(&after.readings, inside))
        } else {
            Joined::Same(fitting)
        };
    }
    // A county is never as well known as a large city.
    let town = before
        .readings
        .iter()
        .filter_map(|reading| match reading {
            Reading::City(city) => Some((city.thousands, city.country)),
            Reading::Part(region, _) => Some((0, region.country)),
            Reading::Region(_) | Reading::Country(_) => None,
        })
        .max_by_key(|(thousands, _)| *thousands);
    let Some((thousands, country)) = town else {
        // "US, California" and "Germany - Berlin" go from large to small.
        let fits = |b: &Reading| before.readings.iter().any(|a| b.is_in(*a));
        let inside: Vec<Reading> = after.readings.iter().copied().filter(fits).collect();
        return if inside.is_empty() {
            Joined::Apart
        } else {
            Joined::Same(inside)
        };
    };
    let is_region = |reading: &Reading| matches!(reading, Reading::Region(_));
    // "New York, Buffalo" and "London, Germany" are two places each.
    if !after.is_code && !likely(after.readings.clone()).iter().all(is_region) {
        return Joined::Apart;
    }
    let abroad = after
        .readings
        .iter()
        .all(|reading| reading.country() != country);
    // There are Georgetowns in several states, so "Georgetown, IN" is one more.
    let is_common = before.readings.iter().any(|one| {
        let same = |reading: &Reading| reading.country() == one.country();
        after.readings.iter().any(same)
    });
    let enough = if is_common { LARGE_CITY } else { KNOWN_CITY };
    if thousands < enough || before.is_side {
        // "Halifax, NC" and "East Berlin, Pennsylvania" are towns too small for the table.
        Joined::Same(after.readings.clone())
    } else if !abroad {
        // "San Francisco, NY" is a list.
        Joined::Apart
    } else if thousands < LARGE_CITY || after.readings.iter().any(is_region) {
        // "Manchester, PA" is a small town, and "Milano, MI" is a large city.
        let either = likely(before.readings.clone());
        Joined::Settled(either.into_iter().chain(after.readings.clone()).collect())
    } else {
        // "Mumbai, MH" has a code of its own country.
        Joined::Ignored
    }
}

/// What a part means in each place that the code after it can stand for, as in
/// "Ontario, CA". States come before countries, so "Concord, CA" is in California
/// and not the village in Canada.
fn in_each_country(code: &[Reading], inside: impl Fn(&[Reading]) -> Vec<Reading>) -> Vec<Reading> {
    let mut found: Vec<Reading> = Vec::new();
    for larger in code {
        let inside = inside(std::slice::from_ref(larger));
        let hidden = !inside.is_empty()
            && inside.iter().all(|reading| {
                let thousands = reading.city().map(|city| city.thousands);
                thousands
                    .is_some_and(|thousands| thousands.saturating_mul(DOMINANT) < largest(&found))
            });
        if !inside.is_empty() && !hidden {
            found.extend(likely(inside));
        }
    }
    // "Salem, IL" is not Jerusalem, which was once called that.
    let is_own = |reading: &Reading| reading.city().is_none_or(|city| city.own_name);
    if code.len() > 1 && found.iter().any(is_own) {
        found.retain(is_own);
    }
    found
}

fn largest(readings: &[Reading]) -> u32 {
    let cities = readings.iter().filter_map(|reading| reading.city());
    cities.map(|city| city.thousands).max().unwrap_or(0)
}

/// Drops the meanings that hardly anyone would intend.
fn likely(readings: Vec<Reading>) -> Vec<Reading> {
    let cities = || readings.iter().filter_map(|reading| reading.city());
    let regions = || readings.iter().filter_map(|reading| reading.region());
    let people =
        |code: CountryCode| gazetteer::country(code).map_or(0, |country| country.thousands);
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
    let any_part = readings
        .iter()
        .any(|reading| matches!(reading, Reading::Part(..)));

    // An old or foreign name counts only when nothing else has that name.
    let is_named = |city: City| {
        city.own_name
            || (!any_part
                && (most_people == 0 || city.thousands >= LARGE_CITY)
                && largest_own.saturating_mul(DOMINANT) <= city.thousands)
    };
    let largest = cities()
        .filter(|city| is_named(*city))
        .map(|city| city.thousands)
        .max()
        .unwrap_or(0);

    let keep = |reading: &Reading| match *reading {
        Reading::Country(_) | Reading::Part(..) => true,
        // "Florida" is the state, not a town of that name in Uruguay, and
        // "New York" is the city, which keeps its state as its region.
        Reading::Region(region) => {
            let is_city = cities().any(|city| {
                city.country == region.country
                    && (city.thousands >= KNOWN_CITY || Reading::City(city).is_in(*reading))
                    && (city.own_name || city.thousands >= LARGE_CITY)
            });
            // Nor is "Manchester" the one in Jamaica.
            let hidden = largest_own >= LARGE_CITY && people(region.country) < SMALL_COUNTRY;
            !is_city
                && !hidden
                && !is_country(region.country)
                && people(region.country).saturating_mul(DOMINANT) >= most_people
        }
        Reading::City(city) => {
            let elsewhere = regions().any(|region| !reading.is_in(Reading::Region(region)));
            is_named(city)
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
        .map(str::trim)
        .enumerate()
        .flat_map(|(position, part)| {
            // People type "vienna, va". Two letters that come first are a word.
            let short = (2..=3).contains(&part.len());
            if position > 0 && short && part.chars().all(|c| c.is_ascii_alphabetic()) {
                read_part(&part.to_ascii_uppercase())
            } else {
                read_part(part)
            }
        })
        .collect()
}

/// A word that surrounds a place's name. `IN` and `OR` are states, unlike "in" and "or".
fn is_around(word: &str) -> bool {
    let folded = fold(word);
    let word_around = |words: &[&str]| words.contains(&folded.as_str());
    (folded.is_empty() || word_around(tables::AROUND) || word_around(tables::SIDES))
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
    let all: Vec<&str> = part
        .split_whitespace()
        .filter(|word| !word.contains(|c: char| c.is_ascii_digit()))
        .collect();
    let is_noise = |word: &&str| is_around(word) || tables::REMOTE.contains(&fold(word).as_str());
    let first = all
        .iter()
        .position(|word| !is_noise(word))
        .unwrap_or(all.len());
    let last = all
        .iter()
        .rposition(|word| !is_noise(word))
        .map_or(first, |last| last + 1);
    let words = &all[first..last];
    if words.is_empty() {
        return Vec::new();
    }
    let trimmed = words.join(" ");
    let is_side = all[..first]
        .iter()
        .chain(&all[last..])
        .any(|word| tables::SIDES.contains(&fold(word).as_str()));
    if trimmed != part
        && let Some(found) = look_up(&trimmed)
        && let Some(found) = if is_side { side_of(found) } else { Some(found) }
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
    let larger = |part: &Part| matches!(part, Part::Named(named) | Part::TimeZone(named) if named.readings.iter().any(|reading| reading.city().is_none()));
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

/// What "East Berlin" or "Northern Virginia" says about Berlin or Virginia. Most
/// names with such a word are of another place than the name without it.
fn side_of(whole: Part) -> Option<Part> {
    let people =
        |code: CountryCode| gazetteer::country(code).map_or(0, |country| country.thousands);
    let has_sides = |reading: &Reading| match reading {
        Reading::City(city) => city.own_name && city.thousands >= LARGE_CITY,
        Reading::Region(region) => people(region.country) > LARGE_COUNTRY,
        Reading::Part(..) => false,
        Reading::Country(_) => true,
    };
    match whole {
        Part::Named(named) if !named.is_code => {
            let readings: Vec<Reading> = named.readings.into_iter().filter(has_sides).collect();
            (!readings.is_empty()).then_some(Part::Named(Named {
                readings,
                is_side: true,
                ..named
            }))
        }
        whole => Some(whole),
    }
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
        readings.extend(CountryCode::new(&code).map(Reading::Country));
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
    readings.extend(
        tables::part_named(folded)
            .and_then(|(name, country, code)| {
                Some((gazetteer::region(CountryCode::new(country)?, code)?, name))
            })
            .map(|(region, name)| Reading::Part(region, name)),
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
    let named = Named {
        readings,
        is_code,
        is_side: false,
        is_settled: false,
    };
    if named.readings.is_empty() {
        None
    } else if tables::TIME_ZONES.contains(&code.as_str()) {
        Some(Part::TimeZone(named))
    } else {
        Some(Part::Named(named))
    }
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
