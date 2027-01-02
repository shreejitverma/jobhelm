//! Where a job is, read from the words its employer used.
//!
//! Employers write places in every possible way: "Vienna, VA", "Bengaluru",
//! "US-CA-San Jose", "Remote - EMEA". [`place_of`] reads them with a table of
//! countries, regions, and cities from GeoNames (see `docs/THIRD_PARTY.md`).
//! A name that several places share keeps them all, and a job is left out only
//! when none of them can be the place someone wants.

mod gazetteer;
mod parse;
mod tables;

use std::fmt;

use serde::{Serialize, Serializer};

pub(crate) use parse::says_remote;
pub use parse::{place_of, wanted_of};
pub(crate) use tables::REMOTE;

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

/// How far around a city a place can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// The city itself.
    City,
    /// Its region has the same name, and may be what is meant, as in "New York".
    Region,
    /// The towns around it in these regions.
    Regions(&'static [&'static str]),
    /// The towns around it, some in another region, as in "Greater Boston".
    Country,
}

/// One meaning of a name: a city, a region, or a whole country.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Spot {
    country: CountryCode,
    /// The state, province, or other first division of the country.
    region: Option<&'static str>,
    /// The county or other part of the region, when the location names it.
    area: Option<&'static str>,
    /// The city's usual English name.
    city: Option<&'static str>,
    /// The part of the city, when the location names it.
    district: Option<&'static str>,
    reach: Reach,
    /// Someone who types only the name can have this one in mind.
    likely: bool,
}

impl Spot {
    fn is_same(&self, other: &Self) -> bool {
        let place = |spot: &Self| {
            (
                spot.country,
                spot.region,
                spot.area,
                spot.city,
                spot.district,
            )
        };
        place(self) == place(other)
    }
}

/// What a location says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Place {
    /// The places named, each with everything that its name can mean. An area such
    /// as "EMEA" is one place for each of its countries.
    named: Vec<Vec<Spot>>,
    /// Some of its words are not understood, and could name one more place.
    unclear: bool,
    /// The location itself, folded.
    words: String,
    /// The work can be done from anywhere in the places named, or from
    /// anywhere at all when none is.
    pub remote: bool,
}

impl Place {
    /// False when the text names no place and does not say that the work is remote.
    #[must_use]
    pub fn is_known(&self) -> bool {
        self.remote || !self.named.is_empty()
    }
}

/// Where someone wants to work: any of several places.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wanted {
    any: Vec<Choice>,
    /// The same, when a "remote" at the end is one more choice: "London, remote"
    /// can be remote work in London, or work in London and remote work.
    or_remote: Vec<Choice>,
}

/// One of the places that someone asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    place: Place,
    /// Each city it can mean, by its usual name and by the one that was typed.
    names: Vec<(String, Spot)>,
}

impl Wanted {
    /// False when the text names no place and does not ask for remote work.
    #[must_use]
    pub fn is_known(&self) -> bool {
        !self.any.is_empty()
    }
}

/// Whether a job is where someone wants to work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Match {
    /// It is somewhere else.
    No,
    /// The location is missing, too vague, or could mean several places.
    Maybe,
    /// It is there.
    Yes,
}

/// Compares a job's place, from [`place_of`], with the places someone asks for,
/// from [`wanted_of`]: "India", "Cambridge, UK", and "Leeds or remote" all work.
///
/// Keep the jobs that answer [`Match::Maybe`] too, and say so, rather than hide
/// work that could fit: "London" wanted and "United Kingdom" given is a maybe.
/// Remote work in a country is a yes for every city in it.
///
/// A name that several places share, such as "Dublin", is a maybe for each of
/// them, unless someone asks for it by the same name. A job whose location has
/// words that are not understood is never a no for where it is, and neither is one
/// that names the city, as in "Manchester City Centre", in the right region.
///
/// A wanted place that names nothing matches everything. When someone typed a
/// name and `wanted` is not [`Wanted::is_known`], say so instead of filtering.
#[must_use]
pub fn matches(place: &Place, wanted: &Wanted) -> Match {
    let best = |choices: &[Choice]| {
        choices
            .iter()
            .map(|wanted| matches_one(place, wanted))
            .max()
    };
    match (best(&wanted.any), best(&wanted.or_remote)) {
        (one, other) if one == other => one.unwrap_or(Match::Yes),
        _ => Match::Maybe,
    }
}

fn matches_one(
    place: &Place,
    Choice {
        place: wanted,
        names,
    }: &Choice,
) -> Match {
    if wanted.remote && !place.remote {
        return Match::No;
    }
    if wanted.named.is_empty() {
        return Match::Yes;
    }
    if place.named.is_empty() {
        return Match::Maybe;
    }
    let pairs = wanted
        .named
        .iter()
        .flat_map(|wanted| place.named.iter().map(move |given| (given, wanted)));
    let fit = pairs
        .map(|(given, wanted)| compare(given, wanted, place.remote))
        .max()
        .unwrap_or(Match::No);
    match fit {
        Match::No if place.unclear || names_one_of(place, names) => Match::Maybe,
        Match::Yes if wanted.unclear || leaves_out(place) => Match::Maybe,
        fit => fit,
    }
}

/// True for "Remote (US, except California)", whose names are not all meant.
fn leaves_out(place: &Place) -> bool {
    let words = format!(" {} ", place.words);
    [" except ", " excluding ", " excl ", " not in "]
        .iter()
        .any(|word| words.contains(word))
}

/// True when a location has the name of a city in it, and can be in its region.
fn names_one_of(place: &Place, names: &[(String, Spot)]) -> bool {
    let words = format!(" {} ", place.words);
    names.iter().any(|(name, city)| {
        let fits = |given: &Spot| {
            given.country == city.country
                && (given.region.is_none() || city.region.is_none() || given.region == city.region)
        };
        words.contains(&format!(" {name} ")) && place.named.iter().flatten().any(fits)
    })
}

/// Compares two names by everything that they can mean.
fn compare(given: &[Spot], wanted: &[Spot], remote: bool) -> Match {
    let is_same_name = given.len() == wanted.len()
        && given
            .iter()
            .zip(wanted)
            .all(|(given, wanted)| given.is_same(wanted));
    if is_same_name {
        return Match::Yes;
    }
    let fits = wanted.iter().map(|wanted| {
        let all = || given.iter().map(|given| covers(given, wanted, remote));
        let fit = match (all().min(), all().max()) {
            (Some(Match::Yes), _) => Match::Yes,
            (_, Some(Match::No)) | (None, _) => Match::No,
            _ => Match::Maybe,
        };
        if wanted.likely {
            fit
        } else {
            fit.min(Match::Maybe)
        }
    });
    fits.max().unwrap_or(Match::No)
}

fn covers(given: &Spot, wanted: &Spot, remote: bool) -> Match {
    if given.country != wanted.country {
        let is_whole = |spot: &Spot| spot.region.is_none() && spot.city.is_none();
        return if is_whole(wanted) && tables::is_territory(given.country, wanted.country) {
            Match::Yes
        } else if is_whole(given) && tables::is_territory(wanted.country, given.country) {
            Match::Maybe
        } else {
            Match::No
        };
    }
    // Remote work in a country or region reaches every city in it. Otherwise
    // what the job does not say is unknown.
    let unsaid = if remote { Match::Yes } else { Match::Maybe };
    let agree = |given: Option<&str>, wanted: Option<&str>| match (given, wanted) {
        (_, None) => Match::Yes,
        (None, Some(_)) => unsaid,
        (Some(given), Some(wanted)) if given == wanted => Match::Yes,
        // "New York / Remote" does not say how far remote reaches.
        _ if remote => Match::Maybe,
        _ => Match::No,
    };
    let region = agree(given.region, wanted.region);
    let in_city = agree(given.city, wanted.city);
    let in_area = match (given.area, wanted.area) {
        // In the same city, the county adds nothing.
        _ if wanted.city.is_some() && given.city == wanted.city => Match::Yes,
        // "Silicon Valley" and "Bay Area" can be the same place.
        (Some(given), Some(wanted)) if given != wanted => Match::Maybe,
        (given, wanted) => agree(given, wanted),
    };
    let fit = region
        .min(in_city)
        .min(in_area)
        .min(agree(given.district, wanted.district));
    let may_reach = |from: &Spot, to: &Spot| match from.reach {
        Reach::City => false,
        Reach::Region => region != Match::No,
        Reach::Regions(names) => to.region.is_none_or(|name| names.contains(&name)),
        Reach::Country => true,
    };
    if may_reach(given, wanted) || may_reach(wanted, given) {
        fit.max(Match::Maybe)
    } else {
        fit
    }
}

#[cfg(test)]
mod tests;
