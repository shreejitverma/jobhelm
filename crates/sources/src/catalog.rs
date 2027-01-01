//! A starter list of employers.

use std::sync::LazyLock;

use serde::Serialize;
use ts_rs::TS;

use crate::Board;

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
}

/// Employers across many professions, in alphabetical order.
///
/// Each was read live with `examples/read_boards.rs`, which also checks the
/// list again. Recruitee is left out because its boards close to the public on
/// 10 February 2027, and Workable because it blocked the check.
#[must_use]
pub fn catalog() -> &'static [CatalogEntry] {
    &CATALOG
}

static CATALOG: LazyLock<Vec<CatalogEntry>> = LazyLock::new(|| {
    EMPLOYERS
        .iter()
        .filter_map(|&(company, key, fields)| {
            Some(CatalogEntry {
                company,
                board: Board::from_key(key)?,
                fields,
            })
        })
        .collect()
});

/// Name, board key, and fields. Checked live on 1 January 2027.
#[rustfmt::skip]
const EMPLOYERS: &[(&str, &str, &[&str])] = &[
    ("Accor", "smartrecruiters:accor", &["Hospitality"]),
    ("Achievement First", "greenhouse:achievementfirst", &["Education"]),
    ("ACLU", "greenhouse:aclu", &["Nonprofit", "Law"]),
    ("Aledade", "lever:aledade", &["Healthcare"]),
    ("Anduril Industries", "greenhouse:andurilindustries", &["Government contracting", "Manufacturing", "Engineering"]),
    ("Aramark", "smartrecruiters:aramark", &["Hospitality", "Facilities"]),
    ("Astranis", "greenhouse:astranis", &["Engineering", "Manufacturing"]),
    ("Avery Dennison", "smartrecruiters:averydennison", &["Manufacturing"]),
    ("Axios", "greenhouse:axios", &["Media"]),
    ("Betterment", "greenhouse:betterment", &["Finance"]),
    ("BuzzFeed", "greenhouse:buzzfeed", &["Media"]),
    ("Canva", "smartrecruiters:canva", &["Software", "Design"]),
    ("CERN", "smartrecruiters:cern", &["Science", "Engineering"]),
    ("City of New York", "smartrecruiters:cityofnewyork", &["Government"]),
    ("City of Philadelphia", "smartrecruiters:cityofphiladelphia", &["Government"]),
    ("Cloudflare", "greenhouse:cloudflare", &["Software"]),
    ("Code for America", "greenhouse:codeforamerica", &["Nonprofit", "Software"]),
    ("Continental", "smartrecruiters:continental", &["Manufacturing", "Engineering"]),
    ("Deliveroo", "greenhouse:deliveroo", &["Logistics", "Software"]),
    ("Duolingo", "greenhouse:duolingo", &["Education", "Software"]),
    ("Equinox", "smartrecruiters:equinox", &["Fitness", "Hospitality"]),
    ("Everlane", "greenhouse:everlane", &["Retail"]),
    ("Experian", "smartrecruiters:experian", &["Finance", "Software"]),
    ("Figma", "greenhouse:figma", &["Software", "Design"]),
    ("Flatiron Health", "greenhouse:flatironhealth", &["Healthcare", "Science"]),
    ("Formlabs", "greenhouse:formlabs", &["Manufacturing", "Engineering"]),
    ("GitLab", "greenhouse:gitlab", &["Software"]),
    ("GiveDirectly", "greenhouse:givedirectly", &["Nonprofit"]),
    ("Glossier", "greenhouse:glossier", &["Retail"]),
    ("Great Minds", "greenhouse:greatminds", &["Education"]),
    ("H&M Group", "smartrecruiters:hmgroup", &["Retail", "Design"]),
    ("Hims & Hers", "ashby:hims-and-hers", &["Healthcare"]),
    ("Included Health", "lever:includedhealth", &["Healthcare"]),
    ("IXL Learning", "greenhouse:ixllearning", &["Education", "Software"]),
    ("Khan Academy", "greenhouse:khanacademy", &["Education", "Nonprofit"]),
    ("KIPP", "smartrecruiters:kipp", &["Education"]),
    ("Lemonade", "ashby:lemonade", &["Insurance", "Software"]),
    ("LifeStance Health", "lever:lifestance", &["Healthcare"]),
    ("Linear", "ashby:linear", &["Software"]),
    ("Lucid Motors", "greenhouse:lucidmotors", &["Manufacturing", "Engineering"]),
    ("Lyra Health", "lever:lyrahealth", &["Healthcare"]),
    ("Maven Clinic", "greenhouse:mavenclinic", &["Healthcare"]),
    ("Monzo", "greenhouse:monzo", &["Finance", "Software"]),
    ("Mozilla", "greenhouse:mozilla", &["Software", "Nonprofit"]),
    ("Multiverse", "ashby:multiverse", &["Education"]),
    ("Natera", "greenhouse:natera", &["Healthcare", "Science"]),
    ("NBCUniversal", "smartrecruiters:nbcuniversal3", &["Media"]),
    ("Notion", "ashby:notion", &["Software"]),
    ("Oddball", "greenhouse:oddball", &["Government contracting", "Software"]),
    ("OECD", "smartrecruiters:oecd", &["Government", "Nonprofit"]),
    ("One Acre Fund", "greenhouse:oneacrefund", &["Nonprofit", "Agriculture"]),
    ("Oscar Health", "greenhouse:oscar", &["Insurance", "Healthcare"]),
    ("Primark", "smartrecruiters:primark", &["Retail"]),
    ("ProPublica", "greenhouse:propublica", &["Media", "Nonprofit"]),
    ("Public Storage", "smartrecruiters:publicstorage", &["Retail", "Facilities"]),
    ("Reformation", "greenhouse:reformation", &["Retail", "Design"]),
    ("Ro", "lever:ro", &["Healthcare"]),
    ("Robinhood", "greenhouse:robinhood", &["Finance", "Software"]),
    ("Rocket Lab", "greenhouse:rocketlab", &["Manufacturing", "Engineering"]),
    ("Sweetgreen", "greenhouse:sweetgreen", &["Hospitality"]),
    ("The New York Times", "greenhouse:thenewyorktimes", &["Media"]),
    ("Turner & Townsend", "smartrecruiters:turnertownsend", &["Construction"]),
    ("Veolia", "smartrecruiters:veolia", &["Energy and environment", "Facilities"]),
    ("Vox Media", "greenhouse:voxmedia", &["Media"]),
    ("Wikimedia Foundation", "greenhouse:wikimedia", &["Nonprofit", "Software"]),
    ("William Blair", "greenhouse:williamblair", &["Finance"]),
    ("Wise", "smartrecruiters:wise", &["Finance", "Software"]),
    ("Zipline", "greenhouse:flyzipline", &["Logistics", "Engineering"]),
];

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_entry_is_a_distinct_board_with_fields() {
        assert_eq!(catalog().len(), EMPLOYERS.len(), "a key could not be read");
        let keys: HashSet<_> = catalog().iter().map(|entry| entry.board.key()).collect();
        assert_eq!(keys.len(), EMPLOYERS.len());
        for (entry, (_, key, _)) in catalog().iter().zip(EMPLOYERS) {
            assert_eq!(entry.board.key(), *key);
            assert_ne!(entry.fields, [""; 0]);
            assert!(!matches!(entry.board, Board::Recruitee { .. }) && !entry.board.is_feed());
        }
        assert!(catalog().is_sorted_by_key(|entry| entry.company.to_lowercase()));
    }

    #[test]
    fn an_entry_is_plain_json_for_the_browser() {
        let json = serde_json::to_value(&catalog()[0]).unwrap();
        let want = serde_json::json!({
            "company": "Accor", "board": "smartrecruiters:accor", "fields": ["Hospitality"],
        });
        assert_eq!(json, want);
    }

    #[test]
    fn many_professions_are_covered() {
        let fields: HashSet<_> = catalog()
            .iter()
            .flat_map(|entry| entry.fields)
            .copied()
            .collect();
        for field in [
            "Healthcare",
            "Education",
            "Nonprofit",
            "Retail",
            "Manufacturing",
            "Media",
            "Finance",
            "Government",
        ] {
            assert!(fields.contains(field), "{field}");
        }
        let software = catalog()
            .iter()
            .filter(|entry| entry.fields.contains(&"Software"))
            .count();
        assert!(software * 2 < catalog().len(), "not only for programmers");
    }
}
