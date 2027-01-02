//! Reads a location as it was written.

use super::gazetteer::{self, City, Region};
use super::{Choice, CountryCode, Place, Reach, Spot, Wanted, tables};
use crate::fold::fold;
use crate::text;

/// Cities with at least this many people, in thousands, each count as a meaning of
/// their name. Smaller ones count only when there is no such city.
const TOWN: u32 = 15;
/// A city this many times larger than its namesakes is the one that someone who
/// types its name has in mind.
const DOMINANT: u32 = 8;
/// "Northern Virginia" is a part of Virginia, but "South Tyrol" is not a part of
/// Tyrol. Only regions of countries with more people than this, in thousands, are
/// found by the name that is left after a word such as "northern".
const LARGE_COUNTRY: u32 = 30_000;
/// A city this large, in thousands, is meant too when a region abroad follows it.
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
                self.country() == code || tables::is_territory(self.country(), code)
            }
            (Self::Country(part), Self::Country(code)) => tables::is_territory(part, code),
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
/// Several places, as in "Chicago, London" or "Berlin; Munich", are each kept.
/// A name that several places share, such as "Cambridge", keeps all of them.
/// Words that are not understood are only noted.
#[must_use]
pub fn place_of(location: &str) -> Place {
    // Some jobs list dozens of cities.
    let location = text::start(location, 2_000);
    let remote = says_remote(location);
    let mut place = Place {
        remote,
        words: gazetteer::short_saint(&fold(location)),
        ..Place::default()
    };
    for group in choices(location) {
        let parts = parts(&group);
        place.unclear |= parts.iter().any(|part| matches!(part, Part::Unknown));
        for spots in read_group(parts, remote) {
            if !place.named.contains(&spots) {
                place.named.push(spots);
            }
        }
    }
    place
}

/// Reads where someone wants to work. Words such as "or" divide choices, each of
/// which is enough: "Leeds or remote". "Remote, India" is one choice.
#[must_use]
pub fn wanted_of(text: &str) -> Wanted {
    let known = |text: &str| {
        let place = Some(place_of(text)).filter(Place::is_known)?;
        let names = names_of(&place, text);
        Some(Choice { place, names })
    };
    let choices = choices(text::start(text, 2_000));
    let any: Vec<Choice> = choices.iter().filter_map(|choice| known(choice)).collect();
    let or_remote = choices.iter().flat_map(|choice| {
        let apart = choice.rsplit_once(',').and_then(|(before, last)| {
            let (before, last) = (known(before)?, known(last)?);
            let is_choice =
                !before.place.remote && last.place.remote && last.place.named.is_empty();
            is_choice.then_some([before, last])
        });
        apart.map_or_else(|| known(choice).into_iter().collect(), Vec::from)
    });
    Wanted {
        or_remote: or_remote.collect(),
        any,
    }
}

/// The cities that a wanted place can mean, by each name that a location can have for them.
fn names_of(place: &Place, text: &str) -> Vec<(String, Spot)> {
    let typed: Vec<String> = text
        .split(',')
        .map(|part| gazetteer::short_saint(&fold(part)))
        .filter(|part| !part.is_empty())
        .collect();
    let mut names = Vec::new();
    for spot in place.named.iter().flatten() {
        let Some(city) = spot.city else { continue };
        let is_this = |part: &&String| {
            let mut cities = gazetteer::cities_named(part).into_iter();
            cities.any(|other| (other.name, other.country) == (city, spot.country))
        };
        let usual = gazetteer::short_saint(&fold(spot.district.unwrap_or(city)));
        names.push((usual, spot.clone()));
        if spot.district.is_none() {
            names.extend(
                typed
                    .iter()
                    .filter(is_this)
                    .map(|part| (part.clone(), spot.clone())),
            );
        }
    }
    names
}

/// The parts of a text that do not refer to each other.
fn choices(text: &str) -> Vec<String> {
    let divided = text.replace(" or ", ";").replace(" oder ", ";");
    divided
        .split([';', '/', '|', '\n', '\u{2022}', '\u{b7}', '+'])
        .map(str::to_owned)
        .collect()
}

/// True when a text says that the work is remote, and not that it is "not remote".
pub(crate) fn says_remote(text: &str) -> bool {
    let words = format!(" {} ", fold(text));
    tables::REMOTE.iter().any(|remote| {
        words.match_indices(&format!(" {remote} ")).any(|(at, _)| {
            let before = words[..at].trim_end_matches(" fully");
            !matches!(before.rsplit(' ').next(), Some("no" | "not" | "non"))
        })
    })
}

/// What a place can be, without repeating a town whose name is twice in one region.
fn spots(readings: Vec<Reading>, is_settled: bool) -> Vec<Spot> {
    let largest = largest(&readings);
    // "Milan, MI" is as good for Michigan as for Italy.
    let is_open = is_settled && readings.len() > 1;
    let mut spots: Vec<Spot> = Vec::new();
    for reading in readings {
        let (city, region) = match reading {
            Reading::City(city) => (Some(city), gazetteer::region(city.country, city.region)),
            Reading::Region(region) | Reading::Part(region, _) => (None, Some(region)),
            Reading::Country(_) => (None, None),
        };
        let spot = Spot {
            country: reading.country(),
            region: region.map(|region| region.name),
            area: match reading {
                Reading::Part(_, name) => Some(name),
                _ => city.and_then(|city| city.area),
            },
            city: city.map(|city| city.name),
            district: city.and_then(|city| city.district),
            reach: city.map_or(Reach::City, |city| city.reach),
            likely: !is_open
                && city.is_none_or(|city| city.thousands.saturating_mul(DOMINANT) >= largest),
        };
        if !spots.iter().any(|other| other.is_same(&spot)) {
            spots.push(spot);
        }
    }
    spots
}

/// Reads one group of parts that may refer to each other, as "Vienna, VA, USA"
/// do. Each item returned is one place with all its meanings.
fn read_group(parts: Vec<Part>, remote: bool) -> Vec<Vec<Spot>> {
    let american = |reading: &Reading| matches!(reading.country().as_str(), "US" | "CA");
    let is_abroad = parts
        .iter()
        .any(|part| matches!(part, Part::Named(named) if !named.readings.iter().any(american)));
    let mut found: Vec<Vec<Spot>> = Vec::new();
    let mut named: Vec<Named> = Vec::new();
    for part in parts {
        match part {
            Part::TimeZone(_) if remote && !is_abroad => {}
            Part::Unknown => {}
            // Work in an area can be in each of its countries.
            Part::Area(area) => found.extend(
                members(area)
                    .into_iter()
                    .map(|code| spots(vec![Reading::Country(code)], false)),
            ),
            Part::Named(part) | Part::TimeZone(part) => named.push(part),
        }
    }
    // A country at the end, as in "Cork, CO, Ireland", settles what is before it.
    if let Some(last) = named.last()
        && !last.is_code
        && let Some(country) = country_in(&last.readings)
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
    let meant = |place: Named| {
        let meanings = meanings(&place.readings, place.is_settled);
        spots(meanings, place.is_settled)
    };
    found.extend(places.into_iter().map(meant));
    found
}

/// The country that a name means, unless a region elsewhere has it too, as "Georgia" does.
fn country_in(readings: &[Reading]) -> Option<Reading> {
    let country = readings
        .iter()
        .copied()
        .find(|reading| matches!(reading, Reading::Country(_)))?;
    readings
        .iter()
        .all(|reading| reading.city().is_some() || reading.country() == country.country())
        .then_some(country)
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
    let other = part.readings.iter().any(|reading| match reading {
        Reading::Country(_) => true,
        Reading::City(city) => city.own_name && city.thousands >= LARGE_CITY,
        Reading::Region(_) | Reading::Part(..) => false,
    });
    (other && !part.is_code).then_some(part)
}

/// How a part relates to the one before it.
enum Joined {
    /// Both describe one place, which these readings fit.
    Same(Vec<Reading>),
    /// Like `Same`, and each of these readings stays, however small the town is.
    Settled(Vec<Reading>),
    /// The second part is a local code that means something else elsewhere.
    Ignored,
    /// They are two places.
    Apart,
}

fn join(before: &Named, after: &Named) -> Joined {
    if !after.is_code && is_second_city(before, after) {
        return Joined::Apart;
    }
    let fits = |one: &Reading| {
        let mut larger = after.readings.iter();
        larger.find_map(|larger| one.inside(*larger))
    };
    let fitting: Vec<Reading> = before.readings.iter().filter_map(fits).collect();
    if !fitting.is_empty() {
        // "New York, NY" is the city, and not the state.
        let has_city = |region: &Reading| {
            let mut cities = fitting.iter().filter(|one| one.city().is_some());
            region.region().is_some() && cities.any(|city| city.is_in(*region))
        };
        let fitting = fitting.iter().copied().filter(|one| !has_city(one));
        // "Milan, MI" is a town in Michigan, or Milan with its own short form.
        let is_short = |city: City| {
            let name = fold(city.name);
            let mut regions = after.readings.iter().filter_map(|one| one.region());
            regions.any(|region| {
                region.country != city.country && name.starts_with(&region.code.to_lowercase())
            })
        };
        let abroad = before.readings.iter().copied().filter(|one| {
            let large = |city: City| city.own_name && city.thousands >= LARGE_CITY;
            after.is_code && one.city().is_some_and(|city| large(city) && is_short(city))
        });
        let fitting = fitting.chain(abroad).collect();
        return if after.is_code {
            Joined::Settled(fitting)
        } else {
            Joined::Same(fitting)
        };
    }
    let is_town = |reading: &Reading| matches!(reading, Reading::City(_) | Reading::Part(..));
    let is_country = |reading: &Reading| matches!(reading, Reading::Country(_));
    if !before.readings.iter().any(is_town) {
        // "US, California" and "Germany - Berlin" go from large to small.
        let fits = |b: &Reading| before.readings.iter().any(|a| b.is_in(*a));
        let inside: Vec<Reading> = after.readings.iter().copied().filter(fits).collect();
        return if inside.is_empty() {
            Joined::Apart
        } else if after.is_code && after.readings.iter().any(is_country) {
            // "US, CA" can be two countries.
            Joined::Settled(after.readings.clone())
        } else {
            Joined::Same(inside)
        };
    }
    let regions: Vec<Reading> = after
        .readings
        .iter()
        .copied()
        .filter(|reading| reading.region().is_some())
        .collect();
    // "New York, Buffalo" and "London, Germany" are two places each.
    let names_a_region = !regions.is_empty()
        && !after.readings.iter().any(is_country)
        && largest(&after.readings) < KNOWN_CITY;
    if !after.is_code && !names_a_region {
        return Joined::Apart;
    }
    let larger: Vec<Reading> = if after.is_code {
        let places = after.readings.iter().copied();
        places.filter(|reading| reading.city().is_none()).collect()
    } else {
        regions.clone()
    };
    let in_these =
        |places: &[Reading], city: City| places.iter().any(|place| place.country() == city.country);
    let has_own = before
        .readings
        .iter()
        .any(|reading| reading.city().is_some_and(|city| city.own_name));
    let (here, abroad): (Vec<City>, Vec<City>) = before
        .readings
        .iter()
        .filter_map(|reading| reading.city())
        .filter(|city| city.own_name || !has_own)
        .partition(|city| in_these(&larger, *city));
    let size = |cities: &[City]| cities.iter().map(|city| city.thousands).max().unwrap_or(0);
    if size(&here) >= LARGE_CITY && size(&here) > size(&abroad) {
        // "San Francisco, NY" is a list.
        return Joined::Apart;
    }
    if after.is_code && regions.is_empty() && size(&abroad) >= LARGE_CITY {
        // "Mumbai, MH" has a code of its own country.
        return Joined::Ignored;
    }
    // There are Georgetowns in several states, so "Georgetown, IN" is one more.
    let is_common = here.iter().any(|city| in_these(&regions, *city));
    let least = if is_common {
        LARGE_CITY
    } else if after.is_code {
        TOWN
    } else {
        KNOWN_CITY
    };
    if before.is_side || size(&abroad) < least {
        // "Smallville, TX" and "East Berlin, Pennsylvania" are too small for the table.
        return Joined::Settled(larger);
    }
    // "Bern, BE" has a code of its own country, and "Manchester, PA" is a small town.
    let known = abroad.into_iter().filter(|city| city.thousands >= TOWN);
    Joined::Settled(known.map(Reading::City).chain(larger).collect())
}

/// True for "Boston, New York" and "Zurich, Bern": both are cities, and the first
/// is not in the region of the second. A town there is meant, as in "Troy, New
/// York", unless it is tiny and the name is that of a large city elsewhere.
fn is_second_city(before: &Named, after: &Named) -> bool {
    let own = |named: &Named| -> Vec<City> {
        let cities = named.readings.iter().filter_map(|reading| reading.city());
        cities
            .filter(|city| city.own_name && city.thousands >= TOWN)
            .collect()
    };
    let (first, second) = (own(before), own(after));
    let Some(largest) = first.iter().max_by_key(|city| city.thousands) else {
        return false;
    };
    let least = if largest.thousands >= LARGE_CITY {
        TOWN
    } else {
        0
    };
    let is_inside = before.readings.iter().any(|reading| {
        let is_known = |city: City| city.own_name && city.thousands >= least;
        reading.city().is_some_and(is_known)
            && after.readings.iter().any(|larger| reading.is_in(*larger))
    });
    let is_near = |city: &City| city.country == largest.country;
    second.iter().any(is_near) && !is_inside
}

fn largest(readings: &[Reading]) -> u32 {
    let cities = readings.iter().filter_map(|reading| reading.city());
    cities.map(|city| city.thousands).max().unwrap_or(0)
}

/// Everything that a name can mean. Only what hardly anyone would think of is left
/// out: small towns next to larger ones, and old or foreign names of cities when
/// something else has that name today. When the text has settled where the place is,
/// small towns stay.
fn meanings(readings: &[Reading], is_settled: bool) -> Vec<Reading> {
    let own = |reading: &Reading| reading.city().filter(|city| city.own_name);
    let largest_own = readings
        .iter()
        .filter_map(own)
        .map(|city| city.thousands)
        .max()
        .unwrap_or(0);
    let any_country = readings
        .iter()
        .any(|reading| matches!(reading, Reading::Country(_)));
    let only_cities = readings.iter().all(|reading| reading.city().is_some());
    let keep = |reading: &Reading| match *reading {
        Reading::Country(_) | Reading::Part(..) => true,
        // "New York" is the city, and may be the state around it.
        Reading::Region(region) => !readings.iter().any(|other| {
            *other == Reading::Country(region.country)
                || (own(other).is_some() && other.is_in(*reading))
        }),
        Reading::City(_) if any_country && !is_settled => false,
        Reading::City(city) if city.own_name => {
            is_settled || city.thousands >= TOWN || largest_own < TOWN
        }
        Reading::City(_) if is_settled => largest_own == 0,
        Reading::City(city) => {
            (only_cities || city.thousands >= LARGE_CITY)
                && largest_own.saturating_mul(DOMINANT) <= city.thousands
        }
    };
    let is_region_too = |city: City| {
        readings
            .iter()
            .any(|other| other.region().is_some() && Reading::City(city).is_in(*other))
    };
    readings
        .iter()
        .filter(|reading| keep(reading))
        .map(|reading| match *reading {
            Reading::City(city) if city.reach == Reach::City && is_region_too(city) => {
                Reading::City(City {
                    reach: Reach::Region,
                    ..city
                })
            }
            reading => reading,
        })
        .collect()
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
    fold(word)
        .split_whitespace()
        .all(|word| tables::AROUND.contains(&word) || tables::SIDES.contains(&word))
        && regions_coded(word).next().is_none()
}

/// Reads one part, trying the whole of it first and then its pieces.
fn read_part(part: &str) -> Vec<Part> {
    if part.is_empty() {
        return Vec::new();
    }
    // "Police" and "Central" are also towns, but not in a job's location.
    let whole = look_up(part).filter(|_| !is_around(part));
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
    // "Greater Kansas City" is not about Kansas.
    let has_city = all.get(last).is_some_and(|word| fold(word) == "city")
        && look_up(&all[first..=last].join(" ")).is_some();
    let last = if has_city { last + 1 } else { last };
    let words = &all[first..last];
    if words.is_empty() {
        return whole.into_iter().collect();
    }
    let trimmed = words.join(" ");
    let has_around = |list: &[&str]| {
        let mut around = all[..first].iter().chain(&all[last..]);
        around.any(|word| list.contains(&fold(word).as_str()))
    };
    let is_side = has_around(tables::SIDES);
    if let Some(mut whole) = whole {
        // "East London" is a city in South Africa, and a side of London.
        if is_side
            && let Part::Named(named) = &mut whole
            && let Some(Part::Named(side)) = look_up(&trimmed).and_then(side_of)
        {
            let cities = side.readings.into_iter();
            named
                .readings
                .extend(cities.filter(|reading| reading.city().is_some()));
        }
        return vec![whole];
    }
    if trimmed != part
        && let Some(found) = look_up(&trimmed)
        && let Some(mut found) = if is_side { side_of(found) } else { Some(found) }
    {
        if has_around(tables::BEYOND)
            && let Part::Named(named) = &mut found
        {
            for reading in &mut named.readings {
                if let Reading::City(city) = reading {
                    city.reach = Reach::Country;
                }
            }
        }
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
    let districts: Vec<City> = tables::districts_named(folded)
        .flat_map(|(name, city)| {
            let cities = gazetteer::cities_named(city).into_iter();
            cities
                .filter(|city| city.own_name && city.thousands >= LARGE_CITY)
                .map(move |city| City {
                    district: Some(name),
                    ..city
                })
        })
        .collect();
    if folded.chars().count() > 2 {
        let is_district = |city: &City| {
            let mut around = districts.iter();
            around.any(|other| (other.country, other.region) == (city.country, city.region))
        };
        readings.extend(
            gazetteer::cities_named(folded)
                .into_iter()
                .filter(|city| !is_district(city))
                .map(Reading::City),
        );
    }
    let other_names = tables::CITIES.iter().filter(|(from, _)| *from == folded);
    let meant = other_names.filter_map(|(_, name)| {
        let cities = gazetteer::cities_named(name).into_iter();
        cities
            .filter(|city| city.own_name)
            .max_by_key(|city| city.thousands)
            .map(|city| City {
                reach: if tables::DELHI_NCR.contains(&folded) {
                    Reach::Regions(tables::AROUND_DELHI)
                } else {
                    city.reach
                },
                ..city
            })
    });
    readings.extend(meant.chain(districts).map(Reading::City));
    // "US" and "UK" are words of their own, never a local code.
    let is_code =
        is_code && other.is_none() && readings.iter().any(|reading| reading.city().is_none());
    let named = Named {
        readings,
        is_code,
        is_side: false,
        is_settled: is_code,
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
