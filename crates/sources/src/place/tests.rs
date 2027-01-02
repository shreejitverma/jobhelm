//! Locations as employers write them.

use super::*;

/// A place as short text: everything each name can mean, with `?` when that is
/// more than one thing, then `remote`.
fn short(location: &str) -> String {
    let place = place_of(location);
    let mut words: Vec<String> = Vec::new();
    for spots in &place.named {
        let doubt = if spots.len() > 1 { "?" } else { "" };
        for spot in spots {
            let small = spot.district.or(spot.city).or(spot.area);
            let parts = [small, spot.region, Some(spot.country.as_str())];
            let parts: Vec<&str> = parts.into_iter().flatten().collect();
            words.push(format!("{}{doubt}", parts.join(", ")));
        }
    }
    if place.remote {
        words.push("remote".to_owned());
    }
    words.join("; ")
}

fn countries(location: &str) -> Vec<CountryCode> {
    let place = place_of(location);
    let mut countries: Vec<CountryCode> = place.named.iter().flatten().map(|s| s.country).collect();
    countries.sort_unstable();
    countries.dedup();
    countries
}

fn check(table: &[(&str, &str)]) {
    let wrong: Vec<String> = table
        .iter()
        .filter(|(location, want)| short(location) != *want)
        .map(|(location, want)| format!("{location:?}\n  want {want}\n  got  {}", short(location)))
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn the_region_or_country_after_a_city_decides() {
    check(&[
        ("Indianapolis, IN", "Indianapolis, Indiana, US"),
        ("Vienna, VA", "Vienna, Virginia, US"),
        ("Dublin, OH", "Dublin, Ohio, US"),
        ("London, Ontario", "London, Ontario, CA"),
        ("London, ON, Canada", "London, Ontario, CA"),
        ("Vienna", "Vienna, Vienna, AT?; Vienna, Virginia, US?"),
        ("Vienna, Austria", "Vienna, Vienna, AT"),
        ("Dublin, Ireland", "Dublin, Leinster, IE"),
        ("London", "London, England, GB?; London, Ontario, CA?"),
        ("London, England, United Kingdom", "London, England, GB"),
        ("Cambridge, MA", "Cambridge, Massachusetts, US"),
        ("Cambridge, UK", "Cambridge, England, GB"),
        ("Cambridge (UK)", "Cambridge, England, GB"),
        ("Atlanta, Georgia", "Atlanta, Georgia, US"),
        ("Tbilisi, Georgia", "Tbilisi, Tbilisi, GE"),
        ("Perth, WA", "Perth, Western Australia, AU"),
        ("Seattle, WA", "Seattle, Washington, US"),
        ("Darwin, NT", "Darwin, Northern Territory, AU"),
        ("Adelaide, SA", "Adelaide, South Australia, AU"),
        ("Ontario, California", "Ontario, California, US"),
        ("Bengaluru, Karnataka, India", "Bengaluru, Karnataka, IN"),
        ("Mumbai, MH", "Mumbai, Maharashtra, IN"),
        ("Cork, CO, Ireland", "Cork, Munster, IE"),
        ("Bath, Somerset, United Kingdom", "Bath, England, GB"),
        ("Woodstock, , United Kingdom", "GB"),
        ("Arnhem, GE, Netherlands", "Arnhem, Gelderland, NL"),
        ("Lebanon, Virginia", "Virginia, US"),
        ("Middletown, PA", "Middletown, Pennsylvania, US"),
        ("Seoul, Korea, Republic of", "Seoul, Seoul, KR"),
        (
            "Queretaro, QUERETARO, Mexico",
            "Santiago de Quer\u{e9}taro, Quer\u{e9}taro, MX",
        ),
        (
            "North York, Ontario",
            "Ontario, CA?; Ontario, California, US?",
        ),
        ("Milano, MI, Italia", "Milan, Lombardy, IT"),
        ("Austin, TX, USA", "Austin, Texas, US"),
        (
            "New York, New York, United States",
            "New York City, New York, US",
        ),
        ("Washington, D.C.", "Washington, District of Columbia, US"),
        ("Washington DC", "Washington, District of Columbia, US"),
        ("Halifax, NC, United States", "North Carolina, US"),
        (
            "Peterborough, NH",
            "Peterborough, England, GB?; Peterborough, Ontario, CA?; New Hampshire, US?",
        ),
        ("East Berlin, Pennsylvania", "Pennsylvania, US"),
        ("Lexington, KY", "Lexington, Kentucky, US"),
        ("Culver City, CA", "Culver City, California, US"),
        (
            "East Elmhurst, NY, United States",
            "East Elmhurst, New York, US",
        ),
        ("Oldbury-on-Severn, England, United Kingdom", "England, GB"),
        ("Sofia, , Bulgaria", "Sofia, BG?; Sofia, Sofia-Capital, BG?"),
        ("Reading, Berkshire, UK", "Reading, England, GB"),
    ]);
}

#[test]
fn names_in_other_languages_and_forms() {
    check(&[
        ("Bengaluru", "Bengaluru, Karnataka, IN"),
        ("Bangalore", "Bengaluru, Karnataka, IN"),
        ("M\u{fc}nchen", "Munich, Bavaria, DE"),
        ("Muenchen, Deutschland", "Munich, Bavaria, DE"),
        ("K\u{f6}ln", "K\u{f6}ln, North Rhine-Westphalia, DE"),
        ("Cologne, Germany", "K\u{f6}ln, North Rhine-Westphalia, DE"),
        ("NYC", "New York City, New York, US"),
        ("10115 Berlin", "Berlin, State of Berlin, DE"),
        (
            "Greater London Area",
            "London, England, GB?; London, Ontario, CA?",
        ),
        ("Austin TX", "Austin, Texas, US"),
        ("US-CA-San Francisco", "San Francisco, California, US"),
        ("USA - Texas - Austin", "Austin, Texas, US"),
        ("Germany - Berlin", "Berlin, State of Berlin, DE"),
        ("Sydney NSW", "Sydney, New South Wales, AU"),
        ("Toronto (ON)", "Toronto, Ontario, CA"),
        ("SINGAPORE", "SG"),
        ("Germany", "DE"),
        ("Mexico", "MX"),
        ("Luxembourg, Luxembourg, Luxembourg", "LU"),
        ("Texas", "Texas, US"),
        ("Zug", "Zug, Zug, CH"),
        ("St. Gallen", "Sankt Gallen, Saint Gallen, CH"),
        ("Bavaria", "Bavaria, DE"),
        ("Ontario", "Ontario, CA?; Ontario, California, US?"),
        ("Stratford-upon-Avon", "Stratford-upon-Avon, England, GB"),
    ]);
}

#[test]
fn a_code_of_a_state_and_of_a_country_is_read_by_the_city_before_it() {
    check(&[
        ("Tel Aviv, IL", "Tel Aviv, Tel Aviv, IL"),
        ("Haifa, IL", "Haifa, Haifa, IL"),
        ("Utrecht, NL", "Utrecht, Utrecht, NL"),
        ("The Hague, NL", "The Hague, South Holland, NL"),
        ("Eindhoven, NL", "Eindhoven, North Brabant, NL"),
        ("Bratislava, SK", "Bratislava, Bratislava Region, SK"),
        ("Tirana, AL", "Tirana, Tirana, AL"),
        ("Podgorica, ME", "Podgorica, Podgorica, ME"),
        ("Springfield, IL", "Springfield, Illinois, US"),
        ("Salem, IL", "Salem, Illinois, US"),
        (
            "St. John's, NL",
            "St. John's, Newfoundland and Labrador, CA",
        ),
        (
            "Concord, CA",
            "Concord, California, US?; Concord, Ontario, CA?",
        ),
        ("Valletta, MT", "Montana, US?; MT?"),
        ("Ontario, CA", "Ontario, CA?; Ontario, California, US?"),
        ("Bologna, BO", "Bologna, Emilia-Romagna, IT?; BO?"),
        ("IL", "Illinois, US?; IL?"),
    ]);
}

#[test]
fn codes_count_in_any_letter_case_after_a_place() {
    check(&[
        ("vienna, va", "Vienna, Virginia, US"),
        ("dublin, oh", "Dublin, Ohio, US"),
        ("paris, tx", "Paris, Texas, US"),
        ("london, on", "London, Ontario, CA"),
        ("London, On", "London, Ontario, CA"),
        ("indianapolis, in", "Indianapolis, Indiana, US"),
        ("sydney, nsw", "Sydney, New South Wales, AU"),
        ("in", ""),
    ]);
}

#[test]
fn counties_are_parts_of_their_region() {
    check(&[
        ("West Midlands", "West Midlands, England, GB"),
        ("Birmingham, West Midlands", "Birmingham, England, GB"),
        ("Surrey, UK", "Surrey, England, GB"),
        (
            "Surrey",
            "Surrey, England, GB?; Surrey, British Columbia, CA?",
        ),
        ("Surrey, BC", "Surrey, British Columbia, CA"),
        ("Guildford, Surrey", "Guildford, England, GB"),
        ("Devon", "Devon, England, GB?; Devon, Alberta, CA?"),
        (
            "Hampshire",
            "Hampshire, England, GB?; Hampshire, Illinois, US?",
        ),
        (
            "Norfolk",
            "Norfolk, England, GB?; Norfolk, Virginia, US?; Norfolk, Nebraska, US?",
        ),
        ("Norfolk, VA", "Norfolk, Virginia, US"),
        (
            "Yorkshire",
            "Yorkshire, England, GB?; Yorkshire, Virginia, US?",
        ),
        (
            "Kent",
            "Kent, England, GB?; Kent, Washington, US?; Kent, Ohio, US?",
        ),
        ("Kent, WA", "Kent, Washington, US"),
        ("Dorset, Vermont", "Vermont, US"),
        ("Mayo", "Mayo, Connacht, IE?; Mayo, Maryland, US?"),
        ("Bay Area", "Bay Area, California, US"),
    ]);
}

#[test]
fn a_name_keeps_its_meanings_in_other_countries() {
    check(&[
        (
            "Hull",
            "Hull, Quebec, CA?; Kingston upon Hull, England, GB?",
        ),
        (
            "Berlin, Pennsylvania",
            "Berlin, State of Berlin, DE?; Pennsylvania, US?",
        ),
        ("Birmingham, Alabama", "Birmingham, Alabama, US"),
        ("South London", "London, England, GB"),
        ("South Tyrol", ""),
        ("Northern Virginia", "Virginia, US"),
    ]);
    let columbia = short("Columbia");
    assert!(
        columbia.contains("Columbia, South Carolina, US?"),
        "{columbia}"
    );
}

#[test]
fn several_places_are_all_kept() {
    check(&[
        (
            "Chicago, London",
            "Chicago, Illinois, US; London, England, GB?; London, Ontario, CA?",
        ),
        (
            "Berlin; Munich",
            "Berlin, State of Berlin, DE; Munich, Bavaria, DE",
        ),
        (
            "Berlin, Munich, Germany",
            "Berlin, State of Berlin, DE; Munich, Bavaria, DE",
        ),
        ("Leeds or Munich", "Leeds, England, GB; Munich, Bavaria, DE"),
        (
            "Leeds and Sheffield",
            "Leeds, England, GB; Sheffield, England, GB",
        ),
        (
            "San Francisco, CA, New York, NY",
            "San Francisco, California, US; New York City, New York, US",
        ),
        (
            "San Francisco, CA | New York, NY",
            "San Francisco, California, US; New York City, New York, US",
        ),
        ("NY, TX", "New York, US; Texas, US"),
        ("US, UK", "US; GB"),
        (
            "Georgetown, IN; Terre Haute, IN",
            "Indiana, US?; IN?; Terre Haute, Indiana, US",
        ),
        (
            "Tacoma, WA; Western WA",
            "Tacoma, Washington, US; Washington, US?; Western Australia, AU?",
        ),
        ("Argentina, Brazil", "AR; BR"),
        (
            "Chicago, Lyon, Germany",
            "Chicago, Illinois, US; Lyon, Auvergne-Rh\u{f4}ne-Alpes, FR; DE",
        ),
        ("Oslo, Norway; Oslo, Norway", "Oslo, Oslo, NO"),
    ]);
}

#[test]
fn a_name_with_several_meanings_is_not_guessed() {
    for (location, countries) in [
        ("Cambridge", &["GB", "US", "CA"][..]),
        ("Birmingham", &["GB", "US"]),
        ("Georgia", &["US", "GE"]),
        ("Hyderabad", &["IN", "PK"]),
        ("Newcastle", &["GB", "AU"]),
        ("Smallville, IN", &["US", "IN"]),
        ("CA", &["US", "CA"]),
        ("Manchester, PA", &["GB", "US"]),
    ] {
        let place = place_of(location);
        let found = super::tests::countries(location);
        for code in countries {
            assert!(
                found.contains(&CountryCode::new(code).unwrap()),
                "{location}: {place:?}"
            );
        }
        assert!(
            place.named.iter().all(|spots| spots.len() > 1),
            "{location}: {place:?}"
        );
    }
}

#[test]
fn remote_work_and_areas() {
    check(&[
        (
            "New York, NY / Remote",
            "New York City, New York, US; remote",
        ),
        ("Remote", "remote"),
        ("Anywhere", "remote"),
        ("Remote - US", "US; remote"),
        ("Remote (UK)", "GB; remote"),
        ("Remote, Canada", "CA; remote"),
        ("United States - Remote", "US; remote"),
        ("Leeds / Remote (UK)", "Leeds, England, GB; GB; remote"),
        ("Remote in Germany", "DE; remote"),
        ("Home based, India", "IN; remote"),
        ("Remote (EST)", "remote"),
        ("Remote (ET)", "remote"),
        ("Remote (PT)", "remote"),
        ("Remote, US (EST)", "US; remote"),
        ("Lisbon, PT / Remote", "Lisbon, Lisbon, PT; remote"),
        ("Remote - PT, ES", "PT; ES; remote"),
    ]);
    let has =
        |location: &str, code: &str| countries(location).contains(&CountryCode::new(code).unwrap());
    assert!(place_of("Remote - EMEA").remote);
    for code in ["DE", "GB", "ZA", "AE", "TR"] {
        assert!(has("Remote - EMEA", code), "{code}");
    }
    assert!(!has("Remote - EMEA", "US") && !has("Remote - EMEA", "IN"));
    assert!(has("APAC", "IN") && has("APAC", "AU") && !has("APAC", "DE"));
    assert!(has("LATAM", "BR") && has("LATAM", "MX") && !has("LATAM", "US"));
    assert_eq!(countries("EU").len(), 27);
}

#[test]
fn words_that_are_not_places_are_ignored() {
    for location in [
        "",
        "  ",
        "Various",
        "Multiple locations",
        "Hybrid",
        "Head office",
        "Police",
        "Northeast",
        "TBD",
        "---",
        "123",
        "Nationwide",
        "\u{1f600}",
    ] {
        assert!(!place_of(location).is_known(), "{location}");
    }
    let long = "Berlin, ".repeat(10_000);
    assert_eq!(place_of(&long).named.len(), 1);
}

#[test]
fn a_job_is_compared_with_what_is_wanted() {
    use Match::{Maybe, No, Yes};
    for (job, wanted, want) in [
        ("Bengaluru", "India", Yes),
        ("Bengaluru", "Bangalore", Yes),
        ("Indianapolis, IN", "India", No),
        ("Indianapolis, IN", "United States", Yes),
        ("Dublin, OH", "Dublin", Maybe),
        ("Dublin", "Ireland", Maybe),
        ("Dublin", "Dublin", Yes),
        ("Dublin, Ireland", "Dublin", Yes),
        ("London, Ontario", "London", Maybe),
        ("London, Ontario", "Canada", Yes),
        ("London, Ontario", "Ontario", Yes),
        ("Chicago, London", "London", Yes),
        ("Chicago, London", "Illinois", Yes),
        ("Chicago, London", "Paris", No),
        ("Cambridge", "Cambridge, UK", Maybe),
        ("Cambridge", "United States", Maybe),
        ("Cambridge", "France", No),
        ("Cambridge, UK", "Cambridge", Yes),
        ("United Kingdom", "London", Maybe),
        ("Remote - EMEA", "Germany", Yes),
        ("Remote - EMEA", "Berlin", Yes),
        ("Remote - EMEA", "United States", No),
        ("Remote - US", "Chicago", Yes),
        ("New York, NY / Remote", "New York", Yes),
        ("New York, NY / Remote", "Chicago", Maybe),
        ("New York, NY / Remote", "remote", Yes),
        ("New York, NY / Remote", "remote, India", No),
        ("New York, NY", "remote", No),
        ("Remote", "India", Maybe),
        ("", "India", Maybe),
        ("Berlin", "", Yes),
        ("EMEA", "Berlin", Maybe),
        ("Tel Aviv, IL", "Israel", Yes),
        ("Tel Aviv, IL", "Illinois", No),
        ("Utrecht, NL", "Netherlands", Yes),
        ("Valletta, MT", "Malta", Maybe),
        ("Ontario, CA", "California", Maybe),
        ("Ontario, CA", "Canada", Maybe),
        ("Remote (EST)", "United States", Maybe),
        ("Vienna, VA", "vienna, va", Yes),
        ("Vienna, Austria", "vienna, va", No),
        ("Birmingham, West Midlands", "United Kingdom", Yes),
        ("West Midlands", "United Kingdom", Yes),
        ("West Midlands", "West Midlands", Yes),
        ("Guildford, Surrey", "Surrey", Yes),
        ("Guildford", "Surrey", Maybe),
        ("Guildford, UK", "Guildford, Surrey", Yes),
        ("Surrey, UK", "Guildford", Maybe),
        ("Canterbury, Kent", "Surrey", Maybe),
        ("Hull, UK", "Hull", Yes),
        ("Los Angeles", "Bay Area", Maybe),
        ("Bay Area", "California", Yes),
        ("Chicago", "Bay Area", No),
    ] {
        assert_eq!(
            matches(&place_of(job), &wanted_of(wanted)),
            want,
            "{job:?} for {wanted:?}"
        );
    }
}

/// A job is left out only when its place cannot be the one asked for.
#[test]
fn a_shared_name_never_hides_a_job() {
    for (job, wanted) in [
        ("Savannah", "Savannah, GA"),
        ("Santa Barbara", "Santa Barbara, CA"),
        ("Canterbury", "Canterbury, UK"),
        ("Hamilton", "Hamilton, OH"),
        ("Hamilton", "New Zealand"),
        ("Kingston", "Kingston, ON"),
        ("Waterloo", "Waterloo, ON"),
        ("Salisbury", "Salisbury, UK"),
        ("Canton", "Canton, OH"),
        ("Alexandria", "Alexandria, VA"),
        ("Alexandria, VA", "Alexandria"),
        ("Perth", "Perth, UK"),
        ("Boston", "Boston, MA"),
        ("Dublin", "Dublin, OH"),
        ("Vienna", "vienna, va"),
        ("Wellington", "Wellington, UK"),
        ("Victoria", "Victoria, BC"),
        ("Victoria", "Australia"),
        ("Florida", "United States"),
        ("Remote (US/CA)", "Canada"),
        ("US & CA", "Canada"),
        ("US/DE", "Germany"),
        ("US/IL", "Israel"),
        ("US, IN", "India"),
        ("US, IN", "United States"),
        ("Bern, BE", "Switzerland"),
        ("Bergamo (BG)", "Italy"),
        ("Basel, BS", "Switzerland"),
        ("St. Gallen, SG", "Switzerland"),
        ("NYC / LA", "Louisiana"),
        ("International", "France"),
        ("East London", "London"),
        ("East London", "South Africa"),
        ("Boston, Lincs", "Boston, UK"),
        ("Buffalo, NY", "New York"),
        ("San Francisco Bay Area", "Oakland, CA"),
        ("Greater Boston", "Cambridge, MA"),
        ("Washington DC Metro Area", "Arlington, VA"),
        ("London", "Croydon"),
    ] {
        assert_eq!(
            matches(&place_of(job), &wanted_of(wanted)),
            Match::Maybe,
            "{job:?} for {wanted:?}"
        );
    }
    for (job, wanted) in [
        ("Savannah, GA", "Savannah"),
        ("Canterbury, Kent", "Canterbury"),
        ("Remote (US/CA)", "United States"),
        ("SF", "San Francisco, CA"),
        ("NYC / LA", "LA"),
        ("NYC / LA", "New York"),
        ("Remote - NA", "United States"),
        ("Central America", "Panama"),
        ("Palestine, TX", "Texas"),
        ("Brooklyn, NY", "New York"),
        ("Brooklyn, NY", "NYC"),
        ("Greater Boston", "Boston"),
        ("London, UK", "London"),
        ("New York", "New York, NY"),
        ("New York", "United States"),
        ("Croydon, UK", "London"),
    ] {
        assert_eq!(
            matches(&place_of(job), &wanted_of(wanted)),
            Match::Yes,
            "{job:?} for {wanted:?}"
        );
    }
    for (job, wanted) in [
        ("Central America", "United States"),
        ("Palestine", "Texas"),
        ("Chicago", "Los Angeles"),
        ("Springfield, IL", "Springfield, MA"),
        ("Camden, NJ", "London"),
        ("Paris, France", "Paris, TX"),
        ("London (no remote)", "remote"),
        ("London (not remote)", "remote"),
        ("Non-remote, Leeds", "remote"),
        ("Home Office, London", "remote"),
    ] {
        assert_eq!(
            matches(&place_of(job), &wanted_of(wanted)),
            Match::No,
            "{job:?} for {wanted:?}"
        );
    }
}

/// In a list of cities, each one is found.
#[test]
fn no_city_of_a_list_is_lost() {
    use Match::{Maybe, No, Yes};
    for (job, wanted, want) in [
        ("SF, NYC", "New York", Yes),
        ("San Francisco, NYC", "New York", Yes),
        ("London, NYC", "New York", Yes),
        ("NYC, SF", "San Francisco", Yes),
        ("New York", "SF, NYC", Yes),
        ("Boston, New York", "Boston, MA", Maybe),
        ("Boston, New York", "Boston", Yes),
        ("Boston, New York", "New York", Yes),
        ("Boston, New York, San Francisco", "Boston", Yes),
        ("Zurich, Bern", "Zurich", Yes),
        ("Graz, Salzburg", "Graz", Yes),
        ("Porto, Braga", "Porto", Yes),
        ("Buffalo, New York", "Buffalo, NY", Yes),
        ("Rochester, New York", "Rochester, MN", No),
        ("Troy, New York", "New York City", No),
        ("Troy, New York", "Troy, NY", Yes),
        ("Troy, New York", "Troy, MI", No),
        ("Long Beach, New York", "New York City", No),
        ("Long Beach, New York", "Long Beach, NY", Yes),
        ("Lancaster, New York", "New York City", No),
        ("Auburn, New York", "New York City", No),
        ("Lakewood, Washington", "Washington, DC", No),
        ("Lakewood, Washington", "Lakewood, WA", Yes),
        ("Aberdeen, Washington", "Washington, DC", No),
        ("Aberdeen, Washington", "Aberdeen, WA", Yes),
        ("San Juan, PR, US", "Puerto Rico", Yes),
        ("San Juan, PR, US", "San Juan, PR", Yes),
        ("San Juan, PR, US", "Texas", No),
        ("San Juan, PR, US", "United States", Yes),
        ("Bayamon, PR, US", "Puerto Rico", Yes),
        ("Hagatna, GU, US", "Guam", Yes),
        ("Douglas, IM, UK", "Isle of Man", Yes),
        ("Remote - US", "Puerto Rico", Maybe),
        ("Greater Kansas City", "Kansas City, MO", Maybe),
        ("Kansas City metro", "Missouri", Maybe),
        ("Kansas City, MO", "Kansas City area", Yes),
        ("Jersey City area", "Jersey City", Yes),
        ("Jersey City area", "New Jersey", Yes),
        ("Panama City area", "Panama City", Yes),
        ("Leeds City Centre", "Leeds", Maybe),
        ("Remote (US, except California)", "California", Maybe),
        ("Remote - US (excluding Colorado)", "Denver", Maybe),
        ("Remote (US, except California)", "remote", Yes),
    ] {
        assert_eq!(
            matches(&place_of(job), &wanted_of(wanted)),
            want,
            "{job:?} for {wanted:?}"
        );
    }
}

/// Whoever types a city finds the jobs whose location has its name in it.
#[test]
fn a_part_of_a_city_that_names_it_is_never_hidden() {
    use Match::{Maybe, No, Yes};
    for (job, wanted, want) in [
        ("Manchester City Centre, UK", "Manchester", Maybe),
        ("Melbourne CBD, VIC, Australia", "Melbourne", Maybe),
        ("Sydney Central Business District", "Sydney", Maybe),
        ("Downtown Vancouver, BC", "Vancouver", Maybe),
        ("Downtown Brooklyn, NY", "Brooklyn", Maybe),
        ("Chicago Loop, IL", "Chicago", Maybe),
        ("Paris 9e, France", "Paris", Maybe),
        ("Paris 15e Arrondissement, France", "Paris", Maybe),
        ("Amsterdam Zuid", "Amsterdam", Maybe),
        ("Liverpool City Centre", "Liverpool", Maybe),
        ("Delhi NCR", "Noida", Maybe),
        ("Delhi NCR", "Gurgaon", Maybe),
        ("Delhi NCR", "Ghaziabad", Maybe),
        ("NCR", "Gurugram", Maybe),
        ("Delhi NCR", "Delhi", Yes),
        ("Noida", "Delhi NCR", Maybe),
        ("Bengaluru", "Delhi NCR", No),
        ("Mumbai", "Delhi NCR", No),
        ("Delhi NCR", "Bangalore", No),
        ("India", "Delhi NCR", Maybe),
        ("Derry, UK", "Londonderry", Yes),
        ("Londonderry, UK", "Derry", Yes),
        ("New London, CT", "London, UK", No),
        ("New York, NY", "York, UK", No),
        ("Vancouver, WA", "Vancouver, BC", No),
        ("Manchester City Centre, UK", "Leeds", No),
        ("Downtown Vancouver, BC", "Toronto", No),
    ] {
        assert_eq!(
            matches(&place_of(job), &wanted_of(wanted)),
            want,
            "{job:?} for {wanted:?}"
        );
    }
}

/// Each of these was hidden once.
#[test]
fn a_job_that_can_fit_is_never_hidden() {
    use Match::{Maybe, No, Yes};
    for (job, wanted, want) in [
        ("Leeds, UK", "Leeds or remote", Yes),
        ("Leeds, UK", "Leeds; remote", Yes),
        ("Leeds, UK", "remote / Leeds", Yes),
        ("Remote - US", "Leeds or remote", Yes),
        ("Remote - US", "Leeds, Ontario, or remote", Yes),
        ("York, UK", "Leeds or remote", No),
        ("London, UK", "London, remote", Maybe),
        ("Remote - UK", "London, remote", Yes),
        ("Leeds, UK", "London, remote", No),
        ("Bengaluru", "remote, India", No),
        ("Remote - India", "remote, India", Yes),
        ("Bengaluru", "India (remote)", No),
        ("South East", "United Kingdom", Maybe),
        ("South East", "London", Maybe),
        ("South East", "Kent", Maybe),
        ("South-East", "United Kingdom", Maybe),
        ("South West", "Bristol", Maybe),
        ("North West", "Manchester", Maybe),
        ("St. Louis, MO", "Saint Louis", Yes),
        ("Saint Louis", "United States", Maybe),
        ("St Louis", "Saint Louis", Yes),
        ("St Albans, UK", "Saint Albans", Yes),
        ("Saint Albans, UK", "St. Albans, UK", Yes),
        ("St. Lucia", "Saint Lucia", Yes),
        ("Milan, MI", "Italy", Maybe),
        ("Milan, MI", "Michigan", Maybe),
        ("Milan, Italy", "Milan, MI", Maybe),
        ("Milan, MI", "France", No),
        ("Canary Wharf", "London", Yes),
        ("City of London, UK", "London", Yes),
        ("Smallvillage Quay", "London", Maybe),
        ("Leeds, Smallvillage Quay", "London", Maybe),
        ("Leeds and Smallvillage", "London", Maybe),
        ("London", "Smallvillage Quay, London", Maybe),
        ("Leeds (on-site)", "London", No),
        ("Leeds (2 days a week in the office)", "London", No),
    ] {
        assert_eq!(
            matches(&place_of(job), &wanted_of(wanted)),
            want,
            "{job:?} for {wanted:?}"
        );
    }
    assert!(!wanted_of("Qwertyville").is_known());
}

/// The table says where each town is, so a job there fits its country, however it is written.
#[test]
fn no_town_is_hidden_from_someone_who_asks_for_its_country() {
    let mut hidden = Vec::new();
    for (name, country, thousands) in gazetteer::all_cities() {
        let folded = crate::fold::fold(name);
        // The name of a country or an area means that, and some names are lists.
        let is_larger = gazetteer::country_named(&folded).is_some()
            || tables::COUNTRIES.iter().any(|(from, _)| *from == folded)
            || tables::AREAS
                .iter()
                .any(|area| area.names.contains(&&*folded));
        let is_list = name.contains(['/', '\u{2013}']) || name.contains(" - ");
        if thousands < 15 || is_larger || is_list || folded.len() < 3 {
            continue;
        }
        let wanted = wanted_of(country.name());
        for job in [
            name.to_owned(),
            format!("{name}, {country}"),
            format!("{name}, {}", country.name()),
            format!("{name} / Remote"),
        ] {
            if matches(&place_of(&job), &wanted) == Match::No {
                hidden.push(job);
            }
        }
    }
    hidden.sort_unstable();
    hidden.dedup();
    assert!(hidden.is_empty(), "{} hidden: {hidden:?}", hidden.len());
}

#[test]
fn countries_have_codes_and_names() {
    let gb = CountryCode::new("gb").unwrap();
    assert_eq!(
        (gb.as_str(), gb.name(), gb.to_string()),
        ("GB", "United Kingdom", "GB".to_owned())
    );
    assert_eq!(serde_json::to_string(&gb).unwrap(), "\"GB\"");
    for bad in ["", "G", "GBR", "ZZ", "\u{e9}"] {
        assert_eq!(CountryCode::new(bad), None, "{bad}");
    }
}

#[test]
fn every_name_in_the_tables_is_usable() {
    for (name, code) in tables::COUNTRIES {
        assert_eq!(crate::fold::fold(name), *name);
        assert!(CountryCode::new(code).is_some(), "{name}");
    }
    for (name, country, code) in tables::REGIONS.iter().chain(tables::REGION_CODES) {
        let country = CountryCode::new(country).unwrap();
        assert!(gazetteer::region(country, code).is_some(), "{name}");
    }
    for (country, code, names) in tables::PARTS {
        let country = CountryCode::new(country).unwrap();
        for name in *names {
            assert!(gazetteer::region(country, code).is_some(), "{name}");
            assert!(
                place_of(name)
                    .named
                    .iter()
                    .flatten()
                    .any(|spot| spot.area == Some(*name)),
                "{name}"
            );
        }
    }
    for (name, city) in tables::CITIES {
        assert!(!gazetteer::cities_named(city).is_empty(), "{name}");
    }
    for area in tables::AREAS {
        assert!(
            area.countries
                .iter()
                .all(|code| CountryCode::new(code).is_some()),
            "{:?}",
            area.names
        );
    }
}

/// Random mixes of real pieces and odd characters, the same on every run.
#[test]
fn no_text_can_break_the_readers() {
    const PIECES: &[&str] = &[
        "Berlin",
        "IN",
        "CA",
        "Georgia",
        "New York",
        "Remote",
        "EMEA",
        "US-",
        "-",
        " - ",
        ", ",
        ",",
        ";",
        "/",
        "(",
        ")",
        " and ",
        " or ",
        "\u{e9}",
        "\u{fc}",
        "\u{202e}",
        "\u{1f600}",
        "\u{5317}\u{4eac}",
        "\0",
        "\n",
        "\t",
        "12345",
        "'",
        "\u{df}",
        "\u{130}",
        "of",
        "&",
        "+",
        "|",
    ];
    let mut state: u64 = 42;
    for round in 0..3_000 {
        let mut text = String::new();
        for _ in 0..state % 12 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            text.push_str(PIECES[usize::try_from(state >> 33).unwrap() % PIECES.len()]);
        }
        state = state.wrapping_add(1);
        let place = place_of(&text);
        assert!(
            place.named.iter().all(|spots| !spots.is_empty()),
            "{text:?}"
        );
        assert_eq!(matches(&place, &Wanted::default()), Match::Yes, "{text:?}");
        // Searching reads the whole directory, which is slow without optimization.
        if round % 60 == 0 {
            assert!(crate::search_directory(&text, 3).len() <= 3);
        }
    }
}

/// Measured in a release build; a debug build is many times slower.
#[test]
#[ignore = "measures time; run with --release"]
fn reading_places_is_fast() {
    let start = std::time::Instant::now();
    assert!(!place_of("warm up").is_known());
    eprintln!("first place, table included: {:?}", start.elapsed());
    let samples = [
        "Vienna, VA",
        "Remote - EMEA",
        "Chicago, London",
        "Cambridge",
        "US-CA-San Francisco",
        "Some Unknown Site 12",
    ];
    let start = std::time::Instant::now();
    let found: usize = samples
        .iter()
        .cycle()
        .take(60_000)
        .map(|text| place_of(text).named.len())
        .sum();
    eprintln!("{found} found; one place in {:?}", start.elapsed() / 60_000);
}
