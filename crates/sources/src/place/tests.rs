//! Locations as employers write them.

use super::*;

/// A place as short text: cities and regions with their country, `?` when
/// uncertain, then `remote`.
fn short(location: &str) -> String {
    let place = place_of(location);
    let mut words: Vec<String> = place
        .spots
        .iter()
        .map(|spot| {
            let name = match (spot.city.or(spot.area), spot.region) {
                (Some(city), Some(region)) => format!("{city}, {region}, "),
                (Some(one), None) | (None, Some(one)) => format!("{one}, "),
                (None, None) => String::new(),
            };
            format!(
                "{name}{}{}",
                spot.country,
                if spot.certain { "" } else { "?" }
            )
        })
        .collect();
    if place.spots.is_empty() && !place.countries.is_empty() {
        words.push(format!("{} countries", place.countries.len()));
    }
    if place.remote {
        words.push("remote".to_owned());
    }
    words.join("; ")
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
        ("Vienna", "Vienna, Vienna, AT"),
        ("Vienna, Austria", "Vienna, Vienna, AT"),
        ("Dublin", "Dublin, Leinster, IE"),
        ("London", "London, England, GB"),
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
        ("North York, Ontario", "Ontario, CA"),
        ("Milano, MI, Italia", "Milan, Lombardy, IT"),
        ("Austin, TX, USA", "Austin, Texas, US"),
        (
            "New York, New York, United States",
            "New York City, New York, US",
        ),
        ("Washington, D.C.", "Washington, District of Columbia, US"),
        ("Washington DC", "Washington, District of Columbia, US"),
        ("Halifax, NC, United States", "North Carolina, US"),
        ("Peterborough, NH", "New Hampshire, US"),
        ("East Berlin, Pennsylvania", "Pennsylvania, US"),
        ("Lexington, KY", "Lexington, Kentucky, US"),
        ("Culver City, CA", "Culver City, California, US"),
        (
            "East Elmhurst, NY, United States",
            "East Elmhurst, New York, US",
        ),
        ("Oldbury-on-Severn, England, United Kingdom", "England, GB"),
        ("Sofia, , Bulgaria", "Sofia, Sofia-Capital, BG"),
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
        ("Greater London Area", "London, England, GB"),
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
        ("Florida", "Florida, US"),
        ("Zug", "Zug, Zug, CH"),
        ("St. Gallen", "Sankt Gallen, Saint Gallen, CH"),
        ("Bavaria", "Bavaria, DE"),
        ("Ontario", "Ontario, CA"),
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
        ("Concord, CA", "Concord, California, US"),
        ("Valletta, MT", "Montana, US?; MT?"),
        ("Ontario, CA", "Ontario, California, US?; Ontario, CA?"),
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
        ("Norfolk", "Norfolk, England, GB?; Norfolk, Virginia, US?"),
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
            "Victoria",
            "Victoria, AU?; Victoria, Central and Western, HK?; Victoria, British Columbia, CA?",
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
    let columbia = place_of("Columbia");
    assert!(columbia.spots.iter().all(|spot| !spot.certain));
    assert!(
        columbia
            .spots
            .iter()
            .any(|spot| spot.region == Some("South Carolina"))
    );
}

#[test]
fn several_places_are_all_kept() {
    check(&[
        (
            "Chicago, London",
            "Chicago, Illinois, US; London, England, GB",
        ),
        (
            "Berlin; Munich",
            "Berlin, State of Berlin, DE; Munich, Bavaria, DE",
        ),
        (
            "Berlin, Munich, Germany",
            "Berlin, State of Berlin, DE; Munich, Bavaria, DE",
        ),
        (
            "London or Paris",
            "London, England, GB; Paris, \u{ce}le-de-France, FR",
        ),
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
            "Indiana, US; Terre Haute, Indiana, US",
        ),
        (
            "Tacoma, WA; Western WA",
            "Tacoma, Washington, US; Washington, US",
        ),
        ("Argentina, Brazil", "AR; BR"),
        (
            "London, Paris, Germany",
            "London, England, GB; Paris, \u{ce}le-de-France, FR; DE",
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
        for code in countries {
            assert!(
                place.countries.contains(&CountryCode::new(code).unwrap()),
                "{location}: {place:?}"
            );
        }
        assert!(
            place.spots.iter().all(|spot| !spot.certain),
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
    let countries = |location: &str| place_of(location).countries;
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
        assert_eq!(place_of(location), Place::default(), "{location}");
    }
    let long = "Berlin, ".repeat(10_000);
    assert_eq!(place_of(&long).spots.len(), 1);
}

#[test]
fn a_job_is_compared_with_what_is_wanted() {
    use Match::{Maybe, No, Yes};
    for (job, wanted, want) in [
        ("Bengaluru", "India", Yes),
        ("Bengaluru", "Bangalore", Yes),
        ("Indianapolis, IN", "India", No),
        ("Indianapolis, IN", "United States", Yes),
        ("Dublin, OH", "Dublin", No),
        ("Dublin", "Ireland", Yes),
        ("London, Ontario", "London", No),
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
            matches(&place_of(job), &place_of(wanted)),
            want,
            "{job:?} for {wanted:?}"
        );
    }
}

#[test]
fn countries_have_codes_and_names() {
    let gb = CountryCode::new("gb").unwrap();
    assert_eq!(
        (gb.as_str(), gb.name(), gb.to_string()),
        ("GB", "United Kingdom", "GB".to_owned())
    );
    assert_eq!(serde_json::to_string(&gb).unwrap(), "\"GB\"");
    assert_eq!(serde_json::from_str::<CountryCode>("\"GB\"").unwrap(), gb);
    for bad in ["", "G", "GBR", "ZZ", "\u{e9}"] {
        assert_eq!(CountryCode::new(bad), None, "{bad}");
    }
    let all = countries();
    assert!(all.len() > 240 && all.is_sorted_by_key(|country| country.name));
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
                    .spots
                    .iter()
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
        for spot in &place.spots {
            assert!(place.countries.contains(&spot.country), "{text:?}");
        }
        assert_eq!(matches(&place, &Place::default()), Match::Yes, "{text:?}");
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
    assert_eq!(place_of("warm up"), Place::default());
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
        .map(|text| place_of(text).countries.len())
        .sum();
    eprintln!("{found} found; one place in {:?}", start.elapsed() / 60_000);
}
