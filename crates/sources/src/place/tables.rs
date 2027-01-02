//! Names that the gazetteer does not have: abbreviations, other languages, and
//! areas larger than a country.

use std::{collections::HashMap, sync::LazyLock};

use super::CountryCode;
use crate::fold::fold;

/// Other names of countries, folded.
pub(super) const COUNTRIES: &[(&str, &str)] = &[
    ("usa", "US"),
    ("us", "US"),
    ("united states of america", "US"),
    ("america", "US"),
    ("the us", "US"),
    ("the united states", "US"),
    ("vereinigte staaten", "US"),
    ("etats unis", "US"),
    ("estados unidos", "US"),
    ("uk", "GB"),
    ("the uk", "GB"),
    ("great britain", "GB"),
    ("britain", "GB"),
    ("the united kingdom", "GB"),
    ("royaume uni", "GB"),
    ("reino unido", "GB"),
    ("vereinigtes konigreich", "GB"),
    ("deutschland", "DE"),
    ("allemagne", "DE"),
    ("alemania", "DE"),
    ("bundesweit", "DE"),
    ("osterreich", "AT"),
    ("schweiz", "CH"),
    ("suisse", "CH"),
    ("svizzera", "CH"),
    ("the netherlands", "NL"),
    ("netherlands", "NL"),
    ("nederland", "NL"),
    ("holland", "NL"),
    ("niederlande", "NL"),
    ("belgie", "BE"),
    ("belgique", "BE"),
    ("belgien", "BE"),
    ("espana", "ES"),
    ("espagne", "ES"),
    ("spanien", "ES"),
    ("italia", "IT"),
    ("italien", "IT"),
    ("frankreich", "FR"),
    ("francia", "FR"),
    ("polska", "PL"),
    ("polen", "PL"),
    ("sverige", "SE"),
    ("schweden", "SE"),
    ("norge", "NO"),
    ("danmark", "DK"),
    ("danemark", "DK"),
    ("suomi", "FI"),
    ("brasil", "BR"),
    ("czech republic", "CZ"),
    ("czechia", "CZ"),
    ("cesko", "CZ"),
    ("slovak republic", "SK"),
    ("turkey", "TR"),
    ("turkiye", "TR"),
    ("russia", "RU"),
    ("russian federation", "RU"),
    ("korea", "KR"),
    ("republic of korea", "KR"),
    ("viet nam", "VN"),
    ("uae", "AE"),
    ("emirates", "AE"),
    ("ksa", "SA"),
    ("bharat", "IN"),
    ("hongkong", "HK"),
    ("hong kong sar", "HK"),
    ("macau", "MO"),
    ("taiwan roc", "TW"),
    ("ivory coast", "CI"),
    ("drc", "CD"),
    ("democratic republic of congo", "CD"),
    ("drcongo", "CD"),
    ("rumanien", "RO"),
    ("hellas", "GR"),
    ("magyarorszag", "HU"),
    ("republic of ireland", "IE"),
    ("eire", "IE"),
    ("prc", "CN"),
    ("mainland china", "CN"),
    ("burma", "MM"),
    ("swaziland", "SZ"),
    ("cape verde", "CV"),
    ("north macedonia", "MK"),
    ("macedonia", "MK"),
    ("bosnia", "BA"),
    ("east timor", "TL"),
    ("palestine", "PS"),
];

/// Other names of regions, folded: the country, GeoNames' code, and the name.
pub(super) const REGIONS: &[(&str, &str, &str)] = &[
    ("washington state", "US", "WA"),
    ("new york state", "US", "NY"),
    ("dc", "US", "DC"),
    ("newfoundland", "CA", "05"),
    ("labrador", "CA", "05"),
    ("pei", "CA", "09"),
    ("northern ireland", "GB", "NIR"),
    ("baden wurttemberg", "DE", "01"),
    ("bayern", "DE", "02"),
    ("hessen", "DE", "05"),
    ("niedersachsen", "DE", "06"),
    ("nordrhein westfalen", "DE", "07"),
    ("nrw", "DE", "07"),
    ("rheinland pfalz", "DE", "08"),
    ("sachsen", "DE", "13"),
    ("sachsen anhalt", "DE", "14"),
    ("thuringen", "DE", "15"),
];

/// Areas inside a region, by the region's country and GeoNames' code. England,
/// Wales, Scotland, and Northern Ireland are the regions of the United Kingdom, and
/// Ireland's are its provinces.
pub(super) const PARTS: &[(&str, &str, &[&str])] = &[
    (
        "US",
        "CA",
        &[
            "Bay Area",
            "Northern California",
            "Silicon Valley",
            "SoCal",
            "Southern California",
        ],
    ),
    (
        "GB",
        "ENG",
        &[
            "Bedfordshire",
            "Berkshire",
            "Buckinghamshire",
            "Cambridgeshire",
            "Cheshire",
            "Cornwall",
            "County Durham",
            "Cumbria",
            "Derbyshire",
            "Devon",
            "Dorset",
            "East Anglia",
            "East Midlands",
            "East Riding of Yorkshire",
            "East Sussex",
            "East Yorkshire",
            "Essex",
            "Gloucestershire",
            "Greater Manchester",
            "Hampshire",
            "Herefordshire",
            "Hertfordshire",
            "Huntingdonshire",
            "Isle of Wight",
            "Kent",
            "Lancashire",
            "Leicestershire",
            "Lincolnshire",
            "Merseyside",
            "Middlesex",
            "Midlands",
            "Norfolk",
            "North East England",
            "North West England",
            "North Yorkshire",
            "Northamptonshire",
            "Northumberland",
            "Nottinghamshire",
            "Oxfordshire",
            "Rutland",
            "Shropshire",
            "Somerset",
            "South East England",
            "South West England",
            "South Yorkshire",
            "Staffordshire",
            "Suffolk",
            "Surrey",
            "Sussex",
            "Teesside",
            "Tyne and Wear",
            "Warwickshire",
            "West Midlands",
            "West Sussex",
            "West Yorkshire",
            "Wiltshire",
            "Worcestershire",
            "Yorkshire",
        ],
    ),
    (
        "GB",
        "WLS",
        &[
            "Anglesey",
            "Blaenau Gwent",
            "Brecknockshire",
            "Caernarfonshire",
            "Cardiganshire",
            "Carmarthenshire",
            "Ceredigion",
            "Clwyd",
            "Denbighshire",
            "Dyfed",
            "Flintshire",
            "Glamorgan",
            "Gwent",
            "Gwynedd",
            "Merionethshire",
            "Monmouthshire",
            "Montgomeryshire",
            "Pembrokeshire",
            "Powys",
            "Radnorshire",
            "Rhondda Cynon Taf",
            "South Glamorgan",
            "Vale of Glamorgan",
            "West Glamorgan",
        ],
    ),
    (
        "GB",
        "SCT",
        &[
            "Aberdeenshire",
            "Angus",
            "Argyll",
            "Argyll and Bute",
            "Ayrshire",
            "Banffshire",
            "Berwickshire",
            "Caithness",
            "Clackmannanshire",
            "Dumfries and Galloway",
            "Dumfriesshire",
            "Dunbartonshire",
            "East Ayrshire",
            "East Dunbartonshire",
            "East Lothian",
            "East Renfrewshire",
            "Fife",
            "Highland",
            "Inverclyde",
            "Inverness-shire",
            "Kinross-shire",
            "Kirkcudbrightshire",
            "Lanarkshire",
            "Lothian",
            "Midlothian",
            "Moray",
            "Nairnshire",
            "North Ayrshire",
            "North Lanarkshire",
            "Orkney",
            "Peeblesshire",
            "Perth and Kinross",
            "Perthshire",
            "Renfrewshire",
            "Ross-shire",
            "Roxburghshire",
            "Scottish Borders",
            "Scottish Highlands",
            "Selkirkshire",
            "Shetland",
            "South Ayrshire",
            "South Lanarkshire",
            "Stirlingshire",
            "Sutherland",
            "West Dunbartonshire",
            "West Lothian",
            "Wigtownshire",
        ],
    ),
    (
        "GB",
        "NIR",
        &[
            "County Antrim",
            "County Armagh",
            "County Down",
            "County Fermanagh",
            "County Londonderry",
            "County Tyrone",
            "Fermanagh",
            "Tyrone",
        ],
    ),
    ("IE", "C", &["Leitrim", "Mayo"]),
    (
        "IE",
        "L",
        &["Laois", "Louth", "Meath", "Offaly", "Westmeath"],
    ),
    ("IE", "M", &["Clare", "Kerry", "Tipperary"]),
    ("IE", "U", &["Donegal"]),
];

static PARTS_BY_NAME: LazyLock<HashMap<String, PartNamed>> = LazyLock::new(|| {
    let parts = PARTS.iter().flat_map(|(country, code, names)| {
        names
            .iter()
            .map(move |name| (fold(name), (*name, *country, *code)))
    });
    parts.collect()
});

/// The name of an area inside a region, its country, and GeoNames' code of the region.
pub(super) type PartNamed = (&'static str, &'static str, &'static str);

/// The area inside a region with this folded name.
pub(super) fn part_named(folded: &str) -> Option<PartNamed> {
    let plain = folded.strip_prefix("the ").unwrap_or(folded);
    PARTS_BY_NAME.get(plain).copied()
}

/// Parts of a city that people name instead of it: the city, and its parts.
pub(super) const DISTRICTS: &[(&str, &[&str])] = &[
    (
        "new york city",
        &["Bronx", "Brooklyn", "Manhattan", "Queens", "Staten Island"],
    ),
    (
        "london",
        &[
            "Barking and Dagenham",
            "Barnet",
            "Bexley",
            "Brent",
            "Bromley",
            "Camden",
            "Canary Wharf",
            "City of London",
            "Croydon",
            "Ealing",
            "Enfield",
            "Greenwich",
            "Hackney",
            "Hammersmith and Fulham",
            "Haringey",
            "Harrow",
            "Havering",
            "Hillingdon",
            "Hounslow",
            "Islington",
            "Kensington and Chelsea",
            "Kingston upon Thames",
            "Lambeth",
            "Lewisham",
            "Merton",
            "Newham",
            "Redbridge",
            "Richmond upon Thames",
            "Southwark",
            "Sutton",
            "Tower Hamlets",
            "Waltham Forest",
            "Wandsworth",
            "Westminster",
        ],
    ),
];

static DISTRICTS_BY_NAME: LazyLock<HashMap<String, (&'static str, &'static str)>> =
    LazyLock::new(|| {
        let districts = DISTRICTS
            .iter()
            .flat_map(|(city, names)| names.iter().map(move |name| (fold(name), (*name, *city))));
        districts.collect()
    });

/// The district with this folded name, and its city.
pub(super) fn districts_named(folded: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let plain = folded.strip_prefix("the ").unwrap_or(folded);
    DISTRICTS_BY_NAME.get(plain).copied().into_iter()
}

/// Codes of countries that are also time zones.
pub(super) const TIME_ZONES: &[&str] = &["EST", "ET", "PT"];

/// Postal codes of regions, in capitals: the code, country, and GeoNames' code.
/// The codes of US states are the same in GeoNames, so they are not here.
pub(super) const REGION_CODES: &[(&str, &str, &str)] = &[
    ("AB", "CA", "01"),
    ("BC", "CA", "02"),
    ("MB", "CA", "03"),
    ("NB", "CA", "04"),
    ("NL", "CA", "05"),
    ("NS", "CA", "07"),
    ("ON", "CA", "08"),
    ("PE", "CA", "09"),
    ("QC", "CA", "10"),
    ("SK", "CA", "11"),
    ("YT", "CA", "12"),
    ("NT", "CA", "13"),
    ("NU", "CA", "14"),
    ("ACT", "AU", "01"),
    ("NSW", "AU", "02"),
    ("NT", "AU", "03"),
    ("QLD", "AU", "04"),
    ("SA", "AU", "05"),
    ("TAS", "AU", "06"),
    ("VIC", "AU", "07"),
    ("WA", "AU", "08"),
];

/// Other names of cities, folded, and the spelling to look up as well.
pub(super) const CITIES: &[(&str, &str)] = &[
    ("nyc", "new york city"),
    ("sf", "san francisco"),
    ("la", "los angeles"),
    ("san francisco bay", "san francisco"),
    ("philly", "philadelphia"),
    ("delhi ncr", "delhi"),
    ("ncr", "delhi"),
    ("bombay", "mumbai"),
    ("cdmx", "mexico city"),
    ("frankfurt", "frankfurt am main"),
    ("hull", "kingston upon hull"),
    ("newcastle", "newcastle upon tyne"),
    ("gurgaon", "gurugram"),
    ("londonderry", "derry"),
];

/// Countries' codes for parts of the United States and of the United Kingdom.
const TERRITORIES: &[(&str, &[&str])] = &[
    ("US", &["AS", "GU", "MP", "PR", "VI"]),
    ("GB", &["GG", "IM", "JE"]),
];

/// True when people write one country after the other: "San Juan, PR, US".
pub(super) fn is_territory(part: CountryCode, whole: CountryCode) -> bool {
    let mut owners = TERRITORIES
        .iter()
        .filter(|(owner, _)| *owner == whole.as_str());
    owners.any(|(_, parts)| parts.contains(&part.as_str()))
}

/// Names in [`CITIES`] for Delhi with the towns around it, and the regions those are in.
pub(super) const DELHI_NCR: &[&str] = &["delhi ncr", "ncr"];
pub(super) const AROUND_DELHI: &[&str] = &["Delhi", "Haryana", "Rajasthan", "Uttar Pradesh"];

/// Areas: whole continents by GeoNames' code, and single countries.
pub(super) struct Area {
    pub(super) names: &'static [&'static str],
    pub(super) continents: &'static [&'static str],
    pub(super) countries: &'static [&'static str],
}

const MIDDLE_EAST: &[&str] = &[
    "AE", "BH", "EG", "IL", "IQ", "IR", "JO", "KW", "LB", "OM", "PS", "QA", "SA", "SY", "TR", "YE",
];
const NORTH_AFRICA_AND_MIDDLE_EAST: &[&str] = &[
    "AE", "BH", "DZ", "EG", "IL", "IQ", "IR", "JO", "KW", "LB", "LY", "MA", "OM", "PS", "QA", "SA",
    "SY", "TN", "TR", "YE",
];
const EUROPEAN_UNION: &[&str] = &[
    "AT", "BE", "BG", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GR", "HR", "HU", "IE", "IT",
    "LT", "LU", "LV", "MT", "NL", "PL", "PT", "RO", "SE", "SI", "SK",
];
const EUROPEAN_ECONOMIC_AREA: &[&str] = &[
    "AT", "BE", "BG", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GR", "HR", "HU", "IE", "IS",
    "IT", "LI", "LT", "LU", "LV", "MT", "NL", "NO", "PL", "PT", "RO", "SE", "SI", "SK",
];
const LATIN_AMERICA: &[&str] = &[
    "CR", "CU", "DO", "GT", "HN", "HT", "MX", "NI", "PA", "PR", "SV",
];

pub(super) const AREAS: &[Area] = &[
    Area {
        names: &["emea", "europe middle east and africa"],
        continents: &["EU", "AF"],
        countries: MIDDLE_EAST,
    },
    Area {
        names: &["europe", "europa"],
        continents: &["EU"],
        countries: &[],
    },
    Area {
        names: &["eu", "european union"],
        continents: &[],
        countries: EUROPEAN_UNION,
    },
    Area {
        names: &["eea", "european economic area"],
        continents: &[],
        countries: EUROPEAN_ECONOMIC_AREA,
    },
    Area {
        names: &["dach"],
        continents: &[],
        countries: &["DE", "AT", "CH"],
    },
    Area {
        names: &["benelux"],
        continents: &[],
        countries: &["BE", "NL", "LU"],
    },
    Area {
        names: &["nordics", "nordic", "the nordics"],
        continents: &[],
        countries: &["DK", "FI", "IS", "NO", "SE"],
    },
    Area {
        names: &["scandinavia"],
        continents: &[],
        countries: &["DK", "NO", "SE"],
    },
    Area {
        names: &["baltics"],
        continents: &[],
        countries: &["EE", "LV", "LT"],
    },
    Area {
        names: &["uki", "uk i"],
        continents: &[],
        countries: &["GB", "IE"],
    },
    Area {
        names: &["apac", "asia pacific", "asia pac"],
        continents: &["AS", "OC"],
        countries: &[],
    },
    Area {
        names: &["asia"],
        continents: &["AS"],
        countries: &[],
    },
    Area {
        names: &["anz"],
        continents: &[],
        countries: &["AU", "NZ"],
    },
    Area {
        names: &["oceania"],
        continents: &["OC"],
        countries: &[],
    },
    Area {
        names: &["latam", "latin america"],
        continents: &["SA"],
        countries: LATIN_AMERICA,
    },
    Area {
        names: &["south america"],
        continents: &["SA"],
        countries: &[],
    },
    Area {
        names: &["north america", "noram"],
        continents: &[],
        countries: &["US", "CA", "MX"],
    },
    Area {
        // North America, and Namibia.
        names: &["na"],
        continents: &[],
        countries: &["US", "CA", "MX", "NA"],
    },
    Area {
        names: &["central america"],
        continents: &[],
        countries: &["BZ", "CR", "GT", "HN", "NI", "PA", "SV"],
    },
    Area {
        names: &["americas", "the americas"],
        continents: &["NA", "SA"],
        countries: &[],
    },
    Area {
        names: &["africa"],
        continents: &["AF"],
        countries: &[],
    },
    Area {
        names: &["middle east"],
        continents: &[],
        countries: MIDDLE_EAST,
    },
    Area {
        names: &["mena"],
        continents: &[],
        countries: NORTH_AFRICA_AND_MIDDLE_EAST,
    },
];

/// Words that say the work is remote, folded.
pub(crate) const REMOTE: &[&str] = &[
    "remote",
    "remotely",
    "anywhere",
    "worldwide",
    "wfh",
    "work from home",
    "home based",
    "homebased",
    "homeoffice",
    "teletravail",
    "teletrabajo",
    "remoto",
    "distributed",
    "fully remote",
    "virtual",
];

/// Words for a side of a place. Names have them too: "East Sussex".
pub(super) const SIDES: &[&str] = &[
    "north", "south", "east", "west", "northern", "southern", "eastern", "western",
];

/// Words that take in the towns around a city, some of them across a border between states.
pub(super) const BEYOND: &[&str] = &[
    "area",
    "areas",
    "around",
    "greater",
    "metro",
    "metropolitan",
    "near",
];

/// Words around a place that are not part of its name.
pub(super) const AROUND: &[&str] = &[
    "a",
    "an",
    "any",
    "area",
    "areas",
    "around",
    "based",
    "central",
    "city",
    "continental",
    "county",
    "day",
    "days",
    "district",
    "downtown",
    "eligible",
    "first",
    "flexible",
    "from",
    "fully",
    "global",
    "globally",
    "greater",
    "headquarters",
    "hq",
    "hybrid",
    "in",
    "inner",
    "international",
    "location",
    "locations",
    "main",
    "metro",
    "metropolitan",
    "multiple",
    "national",
    "nationwide",
    "near",
    "of",
    "office",
    "offices",
    "on",
    "only",
    "onsite",
    "police",
    "or",
    "other",
    "our",
    "partially",
    "partly",
    "per",
    "preferred",
    "province",
    "region",
    "republic",
    "site",
    "state",
    "the",
    "time",
    "timezone",
    "timezones",
    "various",
    "week",
    "within",
    "zone",
    "zones",
];
