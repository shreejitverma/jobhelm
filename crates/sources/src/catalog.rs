//! A starter list of employers.

use std::sync::LazyLock;

use serde::Serialize;
use ts_rs::TS;

use crate::{Board, CountryCode};

/// An employer whose board can be followed with one click.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct CatalogEntry {
    /// Employer name.
    pub company: &'static str,
    /// Its board's key, which `Board::from_url` also accepts.
    #[ts(type = "string")]
    pub board: Board,
    /// Kinds of work it mostly hires for.
    pub fields: &'static [&'static str],
    /// Countries it is known to hire in. Empty when not known.
    #[ts(type = "Array<string>")]
    pub countries: Vec<CountryCode>,
}

/// Employers across many professions, in alphabetical order.
///
/// Each was read live with `examples/read_boards.rs`, which also checks the
/// list again. Recruitee is left out because its boards close to the public on
/// 10 February 2027.
#[must_use]
pub fn catalog() -> &'static [CatalogEntry] {
    &CATALOG
}

static CATALOG: LazyLock<Vec<CatalogEntry>> = LazyLock::new(|| {
    EMPLOYERS
        .iter()
        .filter_map(|&(company, key, fields, countries)| {
            let countries = countries
                .iter()
                .filter_map(|code| CountryCode::new(code))
                .collect();
            Some(CatalogEntry {
                company,
                board: Board::from_key(key)?,
                fields,
                countries,
            })
        })
        .collect()
});

type Employer = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

/// Name, board key, fields, and the countries most of its jobs were in when it
/// was read live on 1 January 2027.
#[rustfmt::skip]
const EMPLOYERS: &[Employer] = &[
    ("Absher Construction", "greenhouse:absherconstruction", &["Trades and construction"], &["US"]),
    ("Accor", "smartrecruiters:accor", &["Hospitality"], &["BR", "FR", "AL", "CL", "DE"]),
    ("Achievement First", "greenhouse:achievementfirst", &["Education"], &["US"]),
    ("ACLU", "greenhouse:aclu", &["Nonprofit"], &["US"]),
    ("ALDI Australia", "smartrecruiters:aldistores", &["Retail"], &["AU"]),
    ("Anduril Industries", "greenhouse:andurilindustries", &["Manufacturing"], &["US"]),
    ("Aramark", "smartrecruiters:aramark", &["Hospitality"], &["GB", "IE"]),
    ("Arc'teryx", "lever:arcteryx.com", &["Retail"], &["CA", "US", "GB", "DE", "JP", "KR"]),
    ("Arden University", "teamtailor:ardenuniversity", &["Education"], &["GB"]),
    ("ASOS", "smartrecruiters:asos", &["Retail"], &["GB"]),
    ("Aurora Housing Authority", "smartrecruiters:aurorahousingauthority", &["Public service"], &["US"]),
    ("Avery Dennison", "smartrecruiters:averydennison", &["Manufacturing"], &["US", "VN", "MX", "IN", "NL", "CN"]),
    ("Axios", "greenhouse:axios", &["Media and arts"], &["US"]),
    ("Banff Hospitality Collective", "workable:banffcollective", &["Hospitality"], &["CA"]),
    ("Berliner Verkehrsbetriebe (BVG)", "smartrecruiters:berlinerverkehrsbetriebebvg1", &["Transport and logistics", "Public service"], &["DE"]),
    ("Betterment", "greenhouse:betterment", &["Finance"], &["US"]),
    ("BEW Berliner Energie und Wärme", "smartrecruiters:bew", &["Energy and environment"], &["DE"]),
    ("Beyond Bank Australia", "smartrecruiters:beyondbankaustralia", &["Finance"], &["AU"]),
    ("Biffa", "workable:biffa", &["Energy and environment", "Transport and logistics"], &["GB"]),
    ("Birmingham Disability Resource Centre", "teamtailor:birminghamdisabilityresourcecentre", &["Nonprofit"], &["GB"]),
    ("Blue Bottle Coffee", "lever:bluebottlecoffee", &["Hospitality"], &["US", "JP", "KR"]),
    ("Blue Education", "teamtailor:blueeducation-1694685843", &["Education"], &["CN", "GB"]),
    ("Bosch Home Comfort", "smartrecruiters:bosch-homecomfort", &["Trades and construction", "Manufacturing"], &["US", "IN", "ES", "JP", "MX", "FR"]),
    ("Boston Medical Center", "smartrecruiters:bostonmedicalcenter", &["Healthcare"], &["US"]),
    ("British Asian Trust", "greenhouse:britishasiantrust", &["Nonprofit"], &["IN"]),
    ("Brooke Charter Schools", "greenhouse:brookecharterschools", &["Education"], &["US"]),
    ("Burger King Norge", "teamtailor:burgerkingno", &["Hospitality"], &["NO"]),
    ("Burger King Sverige", "teamtailor:burgerkingsverige", &["Hospitality"], &["SE"]),
    ("BuzzFeed", "greenhouse:buzzfeed", &["Media and arts"], &["US"]),
    ("Caddell Construction", "greenhouse:caddellconstruction", &["Trades and construction"], &["US", "AE"]),
    ("Calhoun County Government", "greenhouse:calhouncounty", &["Public service"], &["US"]),
    ("Canada Infrastructure Bank", "greenhouse:canadainfrastructurebank", &["Public service", "Finance"], &["CA"]),
    ("Canadian Bank Note Company", "smartrecruiters:canadianbanknotecompany", &["Manufacturing"], &["CA", "US"]),
    ("Canadian Helicopters", "smartrecruiters:canadianhelicopters", &["Transport and logistics"], &["CA"]),
    ("Canva", "smartrecruiters:canva", &["Software"], &["AU", "GB", "US", "SG"]),
    ("Centria Healthcare", "greenhouse:centriahealthcare", &["Healthcare"], &["US"]),
    ("CERN", "smartrecruiters:cern", &["Science"], &["CH"]),
    ("charity: water", "lever:charitywater", &["Nonprofit"], &["US"]),
    ("Chicago Public Media", "greenhouse:cpm", &["Media and arts"], &["US"]),
    ("City and County Healthcare Group", "smartrecruiters:citycountyhealthcaregroupltd", &["Healthcare"], &["GB"]),
    ("City and County of San Francisco", "smartrecruiters:cityandcountyofsanfrancisco1", &["Public service"], &["US"]),
    ("City of Fort Worth", "greenhouse:cityoffortworth", &["Public service"], &["US"]),
    ("City of New York", "smartrecruiters:cityofnewyork", &["Public service"], &["US"]),
    ("City of Philadelphia", "smartrecruiters:cityofphiladelphia", &["Public service"], &["US"]),
    ("City of San Antonio", "smartrecruiters:cityofsanantonio", &["Public service"], &["US"]),
    ("City of Ventura", "smartrecruiters:cityofventura", &["Public service"], &["US"]),
    ("Cleveland Construction", "lever:clevelandconstruction", &["Trades and construction"], &["US"]),
    ("Clinton Foundation", "greenhouse:clintonfoundation", &["Nonprofit"], &["US"]),
    ("Cloudflare", "greenhouse:cloudflare", &["Software"], &[]),
    ("Code for America", "greenhouse:codeforamerica", &["Nonprofit"], &["US"]),
    ("Commercial Comm and Electric", "greenhouse:commercialcommandelectric", &["Trades and construction"], &["US"]),
    ("Continental", "smartrecruiters:continental", &["Manufacturing"], &["DE", "US", "AT", "MY", "CN", "RO"]),
    ("County of Grande Prairie No. 1", "smartrecruiters:countyofgrandeprairieno1", &["Public service"], &["CA"]),
    ("CRED", "lever:cred", &["Finance"], &["IN"]),
    ("Deliveroo", "greenhouse:deliveroo", &["Transport and logistics"], &["GB", "AE", "FR"]),
    ("Democracy Prep Public Schools", "greenhouse:democracypreppublicschools", &["Education"], &["US"]),
    ("Dover Park Hospice", "teamtailor:doverparkhospice-1726647805", &["Healthcare"], &["SG"]),
    ("DP Electric", "greenhouse:dpelectric", &["Trades and construction"], &["US"]),
    ("DPD UK", "smartrecruiters:dpdgroupuk1", &["Transport and logistics"], &["GB"]),
    ("Duolingo", "greenhouse:duolingo", &["Software", "Education"], &["US", "CN"]),
    ("Elektromontage", "teamtailor:elektromontage", &["Trades and construction"], &["SE"]),
    ("Elite Hotels", "teamtailor:elitehotels", &["Hospitality"], &["SE"]),
    ("Energy Power Systems Australia", "teamtailor:energypowersystemsaustralia", &["Energy and environment"], &["AU"]),
    ("Enpal", "ashby:enpal", &["Trades and construction", "Energy and environment"], &["DE", "IT"]),
    ("Equinox", "smartrecruiters:equinox", &["Sport and leisure"], &["US"]),
    ("ESSEC Business School", "teamtailor:essec", &["Education"], &["FR"]),
    ("Etablissements publics pour l'intégration", "smartrecruiters:etablissementspublicspourlintegration", &["Public service"], &["CH"]),
    ("Everlane", "greenhouse:everlane", &["Retail"], &["US"]),
    ("Experian", "smartrecruiters:experian", &["Finance"], &["BR", "US", "IN", "GB", "MY"]),
    ("Fairtrade Foundation", "teamtailor:fairtradefoundation", &["Nonprofit"], &["GB"]),
    ("Figma", "greenhouse:figma", &["Software"], &["US", "GB"]),
    ("Five Guys France", "teamtailor:fiveguys-1661932456", &["Hospitality"], &["FR"]),
    ("Flatiron Health", "greenhouse:flatironhealth", &["Science", "Healthcare"], &["US", "GB", "JP", "DE"]),
    ("Formlabs", "greenhouse:formlabs", &["Manufacturing"], &["US", "HU", "DE"]),
    ("GitLab", "greenhouse:gitlab", &["Software"], &["US", "GB", "CA", "PL", "IN", "NL"]),
    ("GiveDirectly", "greenhouse:givedirectly", &["Nonprofit"], &["MZ", "CD", "KE", "MW", "RW", "UG"]),
    ("Glossier", "greenhouse:glossier", &["Retail"], &["US"]),
    ("Goodwill Sacramento", "smartrecruiters:goodwillsacramento", &["Nonprofit"], &["US"]),
    ("Great Falls Hospital", "greenhouse:greatfallshospital", &["Healthcare"], &["US"]),
    ("Greenpeace Nordic", "teamtailor:greenpeacenordic", &["Nonprofit"], &["DK", "NO", "SE"]),
    ("Groww", "greenhouse:groww", &["Finance"], &["IN"]),
    ("Gymshark", "greenhouse:gymshark", &["Retail"], &["GB", "US"]),
    ("H&M Group", "smartrecruiters:hmgroup", &["Retail"], &["US", "JP", "IN", "MY"]),
    ("Helios HVACR Services", "greenhouse:heliosservicepartners25", &["Trades and construction"], &["US"]),
    ("Hiller Plumbing, Heating, Cooling & Electrical", "lever:happyhiller", &["Trades and construction"], &["US"]),
    ("Hillstone Restaurant Group", "smartrecruiters:hillstonerestaurantgroup", &["Hospitality"], &["US"]),
    ("Hims & Hers", "ashby:hims-and-hers", &["Healthcare"], &["US"]),
    ("Home Construction Regulatory Authority", "greenhouse:homeconstructionregulatoryauthority", &["Public service"], &["CA"]),
    ("Hume City Council", "smartrecruiters:humecitycouncil", &["Public service"], &["AU"]),
    ("IKEA Lietuva", "teamtailor:ikealithuania", &["Retail"], &["LT"]),
    ("Inter IKEA Group", "smartrecruiters:interikeagroup", &["Retail", "Manufacturing"], &["PL", "SE", "CN", "NL"]),
    ("International Business University", "greenhouse:internationalbusinessuniversity", &["Education"], &["CA"]),
    ("Inventure Academy", "smartrecruiters:inventureacademy", &["Education"], &["IN"]),
    ("IXL Learning", "greenhouse:ixllearning", &["Education", "Software"], &["US"]),
    ("Jacobs Douwe Egberts", "smartrecruiters:jacobsdouweegberts", &["Manufacturing"], &["MY", "NL", "DE", "BR", "PL", "TH"]),
    ("Keeley Construction", "greenhouse:keeleyconstruction", &["Trades and construction"], &["US"]),
    ("Khan Academy", "greenhouse:khanacademy", &["Education", "Nonprofit"], &["US", "CA"]),
    ("KIPP", "smartrecruiters:kipp", &["Education"], &["US"]),
    ("KPMG Australia", "smartrecruiters:kpmgaustralia1", &["Finance"], &["AU"]),
    ("Lemonade", "ashby:lemonade", &["Finance"], &[]),
    ("Lewis County General Hospital", "greenhouse:lewiscountygeneralhospital", &["Healthcare"], &["US"]),
    ("Library of Parliament of Canada", "smartrecruiters:libraryofparliamentbibliothequeduparlement", &["Public service"], &["CA"]),
    ("LifeStance Health", "lever:lifestance", &["Healthcare"], &["US"]),
    ("Linear", "ashby:linear", &["Software"], &[]),
    ("Liverpool Football Club", "smartrecruiters:liverpoolfootballclub", &["Sport and leisure", "Hospitality"], &["GB"]),
    ("Logistics UK", "workable:logistics-uk", &["Transport and logistics"], &["GB"]),
    ("Los Tacos", "teamtailor:lostacos", &["Hospitality"], &["NO"]),
    ("Louvre Hotels Group", "smartrecruiters:louvrehotelsgroup", &["Hospitality"], &["FR", "PL"]),
    ("Lucid Motors", "greenhouse:lucidmotors", &["Manufacturing"], &["US", "SA"]),
    ("Lush", "greenhouse:lush", &["Retail"], &["US", "CA"]),
    ("LVMH Perfumes & Cosmetics", "smartrecruiters:lvmhperfumescosmetics", &["Retail"], &["US"]),
    ("Lyra Health", "lever:lyrahealth", &["Healthcare"], &["US", "IN"]),
    ("Macdonald Hotels & Resorts", "smartrecruiters:macdonaldhotelsresorts", &["Hospitality"], &["GB"]),
    ("Maven Clinic", "greenhouse:mavenclinic", &["Healthcare"], &["US"]),
    ("Medical College of Wisconsin", "smartrecruiters:medicalcollegeofwi", &["Healthcare", "Education"], &["US"]),
    ("Meesho", "lever:meesho", &["Retail", "Software"], &["IN"]),
    ("MegaCorp Logistics", "greenhouse:megacorplogistics", &["Transport and logistics"], &["US"]),
    ("METRO", "smartrecruiters:metromakro", &["Retail"], &["DE", "PL", "FR", "ES", "IT", "HU"]),
    ("Minnesota Department of Veterans Affairs", "smartrecruiters:minnesotadepartmentofveteransaff", &["Public service", "Healthcare"], &["US"]),
    ("Monzo", "greenhouse:monzo", &["Finance"], &["GB", "IE"]),
    ("Mozilla", "greenhouse:mozilla", &["Software", "Nonprofit"], &["DE", "CA", "FR", "GB", "BE", "FI"]),
    ("Multiverse", "ashby:multiverse", &["Education"], &["GB"]),
    ("Médecins Sans Frontières USA", "greenhouse:msfcareers", &["Nonprofit"], &["US"]),
    ("Médecins Sans Frontières: field work", "greenhouse:workoverseas", &["Nonprofit", "Healthcare"], &[]),
    ("NAC Constructors", "lever:nacsworld", &["Trades and construction"], &["CA"]),
    ("Natera", "greenhouse:natera", &["Science", "Healthcare"], &["US"]),
    ("NBCUniversal", "smartrecruiters:nbcuniversal3", &["Media and arts"], &["US", "GB"]),
    ("NOLA Public Schools", "lever:nolapublicschools", &["Education"], &["US"]),
    ("Notion", "ashby:notion", &["Software"], &["US", "IE", "JP"]),
    ("Nova Scotia Healthcare System", "smartrecruiters:novascotiahealthcaresystem", &["Healthcare"], &["CA"]),
    ("Oddball", "greenhouse:oddball", &["Software", "Public service"], &[]),
    ("OECD", "smartrecruiters:oecd", &["Public service"], &["FR"]),
    ("One Acre Fund", "greenhouse:oneacrefund", &["Nonprofit"], &["RW", "KE", "NG", "UG", "BI", "ET"]),
    ("Ontario Transit Group", "smartrecruiters:ontariotransitgroup", &["Trades and construction"], &["CA"]),
    ("Oscar Health", "greenhouse:oscar", &["Finance", "Healthcare"], &["US"]),
    ("OTTO FUCHS", "smartrecruiters:ottofuchskg", &["Manufacturing"], &["DE"]),
    ("Pan Macmillan", "teamtailor:panmacmillan", &["Media and arts"], &["GB"]),
    ("PharmaChoice Canada", "lever:pharmachoicecanada", &["Healthcare", "Retail"], &["CA"]),
    ("Pharmacy2U", "workable:pharmacy2u", &["Healthcare"], &["GB"]),
    ("Philz Coffee", "greenhouse:philzcoffeecareers", &["Hospitality"], &["US"]),
    ("Portsmouth Hospitals University NHS Trust", "smartrecruiters:portsmouthhospitalsuniversitynhstrust", &["Healthcare"], &["GB"]),
    ("Pratham International", "greenhouse:prathaminternational", &["Nonprofit", "Education"], &["IN", "MG"]),
    ("Primark", "smartrecruiters:primark", &["Retail"], &["US", "ES", "GB", "PT", "IT", "IE"]),
    ("Progress Rail", "smartrecruiters:progressrail", &["Transport and logistics", "Manufacturing"], &["GB"]),
    ("ProPublica", "greenhouse:propublica", &["Media and arts", "Nonprofit"], &["US"]),
    ("Public Storage", "smartrecruiters:publicstorage", &["Retail"], &["US"]),
    ("Qantas Group", "smartrecruiters:qantasgroup", &["Transport and logistics"], &["AU"]),
    ("Raspberry Pi Foundation", "workable:raspberrypifoundation", &["Nonprofit", "Education"], &["GB", "US"]),
    ("Razorpay", "greenhouse:razorpaysoftwareprivatelimited", &["Finance", "Software"], &["IN", "MY"]),
    ("RE:GEN Yorkshire and East Midlands", "teamtailor:regenyorkshireandeastmidlands", &["Trades and construction"], &["GB"]),
    ("Reformation", "greenhouse:reformation", &["Retail"], &["US"]),
    ("REWE International", "smartrecruiters:reweinternationaldienstleistungsgesellschaftmbh", &["Retail"], &["AT"]),
    ("Richmond American University London", "teamtailor:richmondamericanuniversitylondon", &["Education"], &["GB"]),
    ("Ro", "lever:ro", &["Healthcare"], &["US"]),
    ("Robert Bosch Krankenhaus", "smartrecruiters:robertboschkrankenhausgmbh", &["Healthcare"], &["DE"]),
    ("Robinhood", "greenhouse:robinhood", &["Finance"], &["US"]),
    ("Rocket Lab", "greenhouse:rocketlab", &["Manufacturing"], &["US", "NZ"]),
    ("Rocketship Public Schools", "lever:rocketship", &["Education"], &["US"]),
    ("Rossie Young People's Trust", "teamtailor:rossieyoungpeoplestrust", &["Nonprofit"], &["GB"]),
    ("Ryanair", "smartrecruiters:ryanairgroupholdings", &["Transport and logistics"], &["ES", "GB", "IE", "PL", "DE", "LT"]),
    ("San Francisco AIDS Foundation", "greenhouse:sfaf", &["Nonprofit", "Healthcare"], &["US"]),
    ("Scottish Dental Care", "teamtailor:scottishdentalcare", &["Healthcare"], &["GB"]),
    ("Six Senses London", "teamtailor:sixsenseslondon", &["Hospitality"], &["GB"]),
    ("SIXT", "smartrecruiters:sixt", &["Transport and logistics"], &["DE", "US", "ES"]),
    ("Sodexo Australia", "smartrecruiters:sodexo", &["Hospitality"], &["AU"]),
    ("Sodexo Canada", "smartrecruiters:sodexocanadaltd", &["Hospitality"], &["CA"]),
    ("Somerset Cricket", "teamtailor:somersetcricketclub", &["Sport and leisure"], &["GB"]),
    ("Starling Bank", "workable:starling-bank", &["Finance"], &["GB"]),
    ("Sweetgreen", "greenhouse:sweetgreen", &["Hospitality"], &["US"]),
    ("Swiggy", "smartrecruiters:swiggy", &["Transport and logistics", "Software"], &["IN"]),
    ("The Langham, London", "smartrecruiters:thelanghamlondon1", &["Hospitality"], &["GB"]),
    ("The Michael J. Fox Foundation", "greenhouse:themichaeljfoxfoundation", &["Nonprofit"], &["US"]),
    ("The New York Times", "greenhouse:thenewyorktimes", &["Media and arts"], &["US"]),
    ("Transdev Sverige", "teamtailor:transdev", &["Transport and logistics"], &["SE"]),
    ("Turner & Townsend", "smartrecruiters:turnertownsend", &["Trades and construction"], &["GB", "US", "CN", "IN", "TH", "ID"]),
    ("Twin Rivers Unified School District", "teamtailor:twinriversusd", &["Education"], &["US"]),
    ("Uber Freight", "greenhouse:uberfreight", &["Transport and logistics"], &["US", "MX"]),
    ("University of Auckland", "smartrecruiters:theuniversityofauckland", &["Education"], &["NZ"]),
    ("Valor Hospitality", "teamtailor:valorhospitalitygroup", &["Hospitality"], &["GB"]),
    ("Veolia", "smartrecruiters:veolia", &["Energy and environment"], &["FR", "ES", "US", "CO", "PT"]),
    ("Victorian Plumbing", "teamtailor:victorianplumbing", &["Retail"], &["GB"]),
    ("VINCI Energies Norge", "teamtailor:vincienergiesnorge", &["Trades and construction"], &["NO"]),
    ("VINCI Energies UK & RoI", "teamtailor:vincienergiesuk", &["Trades and construction"], &["GB"]),
    ("Viva Energy Australia", "smartrecruiters:vivaenergyaustralia", &["Energy and environment", "Transport and logistics"], &["AU"]),
    ("Vox Media", "greenhouse:voxmedia", &["Media and arts"], &["US"]),
    ("VTS Transport & Logistics", "teamtailor:vtstransportlogistics", &["Transport and logistics"], &["NL"]),
    ("Western Specialty Contractors", "greenhouse:westernspecialtycontractors", &["Trades and construction"], &["US"]),
    ("Western Sydney University", "smartrecruiters:westernsydneyuniversity", &["Education"], &["AU"]),
    ("Western Veterinary Partners", "greenhouse:westernveterinarypartnersllc", &["Healthcare"], &["US"]),
    ("Wikimedia Foundation", "greenhouse:wikimedia", &["Nonprofit"], &[]),
    ("William Blair", "greenhouse:williamblair", &["Finance"], &["US", "GB"]),
    ("Wise", "smartrecruiters:wise", &["Finance"], &["GB", "EE", "BR", "SG", "IN", "US"]),
    ("Wynn Resorts", "smartrecruiters:wynnresorts", &["Hospitality"], &["US"]),
    ("Zipline", "greenhouse:flyzipline", &["Transport and logistics"], &["US"]),
];

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;

    #[test]
    fn every_entry_is_a_distinct_board() {
        assert_eq!(catalog().len(), EMPLOYERS.len(), "a key could not be read");
        let keys: HashSet<_> = catalog().iter().map(|entry| entry.board.key()).collect();
        assert_eq!(keys.len(), EMPLOYERS.len());
        for (entry, (_, key, _, countries)) in catalog().iter().zip(EMPLOYERS) {
            assert_eq!(entry.board.key(), *key);
            assert_eq!(
                Board::from_url(key),
                Some(entry.board.clone()),
                "{key} is how links are read"
            );
            assert_eq!(
                entry.countries.len(),
                countries.len(),
                "{key} has an unknown country"
            );
            assert!((1..=2).contains(&entry.fields.len()), "{key}");
            assert!(!matches!(entry.board, Board::Recruitee { .. }) && !entry.board.is_feed());
        }
        assert!(catalog().is_sorted_by_key(|entry| entry.company.to_lowercase()));
    }

    #[test]
    fn no_field_dominates_and_the_common_ones_are_well_covered() {
        let mut fields: HashMap<&str, usize> = HashMap::new();
        for field in catalog().iter().flat_map(|entry| entry.fields) {
            *fields.entry(field).or_default() += 1;
        }
        for (field, count) in &fields {
            assert!(
                count * 100 <= catalog().len() * 15,
                "{field} has {count} of {}",
                catalog().len()
            );
        }
        for field in [
            "Healthcare",
            "Education",
            "Trades and construction",
            "Transport and logistics",
            "Hospitality",
            "Retail",
            "Public service",
            "Nonprofit",
        ] {
            assert!(
                fields.get(field).is_some_and(|count| *count >= 12),
                "{field}: {fields:?}"
            );
        }
    }

    #[test]
    fn several_countries_are_covered() {
        for (code, least) in [
            ("US", 50),
            ("GB", 25),
            ("IN", 8),
            ("CA", 15),
            ("DE", 12),
            ("AU", 10),
        ] {
            let country = CountryCode::new(code);
            let count = catalog()
                .iter()
                .filter(|entry| entry.countries.iter().any(|c| Some(*c) == country))
                .count();
            assert!(count >= least, "{code}: {count}");
        }
    }

    #[test]
    fn an_entry_is_plain_json_for_the_browser() {
        let json = serde_json::to_value(&catalog()[0]).unwrap();
        let want = serde_json::json!({
            "company": "Absher Construction", "board": "greenhouse:absherconstruction",
            "fields": ["Trades and construction"], "countries": ["US"],
        });
        assert_eq!(json, want);
    }
}
