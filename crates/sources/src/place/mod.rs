//! Where a job is, read from the words its employer used.
//!
//! Employers write places in every possible way: "Vienna, VA", "Bengaluru",
//! "US-CA-San Jose", "Remote - EMEA". [`place_of`] reads them with a table of
//! countries, regions, and cities from GeoNames (see `docs/THIRD_PARTY.md`).
//! A name that could mean several places keeps them all, marked as uncertain.

mod gazetteer;
mod parse;
mod tables;

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use ts_rs::TS;

pub use parse::place_of;

/// A country's two-letter code (ISO 3166-1), such as `GB`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountryCode([u8; 2]);

impl CountryCode {
    /// The country with this code, in either letter case.
    #[must_use]
    pub fn new(code: &str) -> Option<Self> {
        let code = Self::shaped(code)?;
        gazetteer::country(code).map(|country| country.code)
    }

    /// Two letters, whether or not a country has them.
    pub(crate) fn shaped(code: &str) -> Option<Self> {
        let bytes: [u8; 2] = code.as_bytes().try_into().ok()?;
        bytes
            .iter()
            .all(u8::is_ascii_alphabetic)
            .then(|| Self(bytes.map(|b| b.to_ascii_uppercase())))
    }

    /// The code in capital letters.
    #[must_use]
    pub fn as_str(&self) -> &str {
        // Only ASCII letters are ever stored.
        std::str::from_utf8(&self.0).unwrap_or_default()
    }

    /// The country's English name.
    #[must_use]
    pub fn name(self) -> &'static str {
        gazetteer::country(self).map_or("", |country| country.name)
    }
}

impl fmt::Debug for CountryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Display for CountryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for CountryCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for CountryCode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        Self::new(&code).ok_or_else(|| serde::de::Error::custom("not a country code"))
    }
}

/// A country to choose from a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct Country {
    /// Its code.
    #[ts(type = "string")]
    pub code: CountryCode,
    /// Its English name.
    pub name: &'static str,
}

/// Every country, in order of its name.
#[must_use]
pub fn countries() -> Vec<Country> {
    let mut all: Vec<Country> = gazetteer::countries()
        .map(|country| Country {
            code: country.code,
            name: country.name,
        })
        .collect();
    all.sort_by_key(|country| country.name);
    all
}

/// A city, a region, or a whole country.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Spot {
    /// The city's usual English name.
    pub city: Option<&'static str>,
    /// The county or other part of the region, when the location names it.
    pub area: Option<&'static str>,
    /// The state, province, or other first division of the country.
    pub region: Option<&'static str>,
    /// The country.
    pub country: CountryCode,
    /// False when the name could also mean one of the other spots.
    pub certain: bool,
}

/// What a location says.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Place {
    /// Every country the work could be in, each once. Empty when the location
    /// names none, as in "Remote" or "Various".
    pub countries: Vec<CountryCode>,
    /// The places named. Areas such as "EMEA" give only `countries`.
    pub spots: Vec<Spot>,
    /// The work can be done from anywhere in the places named, or from
    /// anywhere at all when none is.
    pub remote: bool,
}

/// Whether a job is where someone wants to work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub enum Match {
    /// It is somewhere else.
    No,
    /// The location is missing, too vague, or could mean several places.
    Maybe,
    /// It is there.
    Yes,
}

/// Compares a job's place with the place someone asks for. Both come from
/// [`place_of`], so "India", "Ontario", "Cambridge, UK", and "remote" all work.
///
/// Keep the jobs that answer [`Match::Maybe`] too, and say so, rather than hide
/// work that could fit: "London" wanted and "United Kingdom" given is a maybe.
/// Remote work in a country is a yes for every city in it.
///
/// A wanted place without countries matches everything. When someone typed a
/// name and `wanted` has no countries and is not remote, the name is unknown:
/// say so instead of filtering.
#[must_use]
pub fn matches(place: &Place, wanted: &Place) -> Match {
    if wanted.remote && !place.remote {
        return Match::No;
    }
    if wanted.countries.is_empty() {
        return Match::Yes;
    }
    if place.countries.is_empty() {
        return Match::Maybe;
    }
    let whole_countries = wanted
        .countries
        .iter()
        .filter(|code| wanted.spots.iter().all(|spot| spot.country != **code));
    let wanted_spots = wanted
        .spots
        .iter()
        .map(|spot| (spot.country, [spot.region, spot.area, spot.city]));
    wanted_spots
        .chain(whole_countries.map(|code| (*code, [None; 3])))
        .map(|(country, wanted)| covers(place, country, wanted))
        .max()
        .unwrap_or(Match::No)
}

fn covers(place: &Place, country: CountryCode, [region, area, city]: [Option<&str>; 3]) -> Match {
    // Remote work in a country or region reaches every city in it. Otherwise
    // what the job does not say is unknown.
    let unsaid = if place.remote {
        Match::Yes
    } else {
        Match::Maybe
    };
    let agree = |given: Option<&str>, wanted: Option<&str>| match (given, wanted) {
        (_, None) => Match::Yes,
        (None, Some(_)) => unsaid,
        (Some(given), Some(wanted)) if given == wanted => Match::Yes,
        // "New York / Remote" does not say how far remote reaches.
        _ if place.remote => Match::Maybe,
        _ => Match::No,
    };
    let here = place.spots.iter().filter(|spot| spot.country == country);
    let named = here
        .map(|spot| {
            let in_area = match (spot.area, area) {
                // In the same city, the county adds nothing.
                _ if city.is_some() && spot.city == city => Match::Yes,
                // "Silicon Valley" and "Bay Area" can be the same place.
                (Some(given), Some(wanted)) if given != wanted => Match::Maybe,
                (given, wanted) => agree(given, wanted),
            };
            let fit = agree(spot.region, region)
                .min(agree(spot.city, city))
                .min(in_area);
            if spot.certain {
                fit
            } else {
                fit.min(Match::Maybe)
            }
        })
        .max();
    // An area such as "EMEA" gives the country without a spot.
    named.unwrap_or_else(|| {
        if place.countries.contains(&country) {
            agree(None, region.or(area).or(city))
        } else {
            Match::No
        }
    })
}

#[cfg(test)]
mod tests;
