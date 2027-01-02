//! Which application is an employer's message about?
//!
//! The company name decides, as whole words in the sender's name or the
//! subject. Failing that, the sender's own domain can. Domains that many
//! employers share never identify a company.

use crate::{Application, Reply, Stage};

/// Domains used by many employers or by private people, without their ending.
const SHARED_DOMAINS: &[&str] = &[
    // Systems that send mail on behalf of employers.
    "adp",
    "applytojob",
    "ashbyhq",
    "avature",
    "bamboohr",
    "breezy",
    "brassring",
    "calendly",
    "codesignal",
    "codility",
    "comeet",
    "cornerstoneondemand",
    "csod",
    "dayforce",
    "dayforcehcm",
    "eightfold",
    "freshteam",
    "gem",
    "goodtime",
    "greenhouse",
    "greenhousemail",
    "hackerrank",
    "hibob",
    "hirevue",
    "icims",
    "jazzhr",
    "jobvite",
    "join",
    "lever",
    "myworkday",
    "myworkdayjobs",
    "oraclecloud",
    "paycom",
    "paycor",
    "paylocity",
    "personio",
    "phenom",
    "phenompeople",
    "pinpointhq",
    "recruitee",
    "rippling",
    "smartrecruiters",
    "successfactors",
    "taleo",
    "teamtailor",
    "teamtailormail",
    "testgorilla",
    "tribepad",
    "ukg",
    "ultipro",
    "workable",
    "workablemail",
    "workday",
    "zohorecruit",
    // Job sites.
    "arbeitnow",
    "glassdoor",
    "indeed",
    "indeedemail",
    "linkedin",
    "monster",
    "reed",
    "remotive",
    "stepstone",
    "themuse",
    "totaljobs",
    "wellfound",
    "xing",
    "ziprecruiter",
    // Free mail.
    "126",
    "163",
    "aol",
    "btinternet",
    "comcast",
    "duck",
    "fastmail",
    "gmail",
    "gmx",
    "googlemail",
    "hey",
    "hotmail",
    "icloud",
    "laposte",
    "libero",
    "live",
    "mac",
    "mail",
    "me",
    "msn",
    "naver",
    "orange",
    "outlook",
    "pm",
    "proton",
    "protonmail",
    "qq",
    "rediffmail",
    "tonline",
    "tutanota",
    "web",
    "yahoo",
    "yandex",
    "ymail",
    "zoho",
    // Bulk mail senders.
    "amazonses",
    "mailgun",
    "mandrillapp",
    "sendgrid",
];

/// Second-level names that belong to a country's registry, as in `co.uk`.
const REGISTRY_NAMES: &[&str] = &[
    "ac", "co", "com", "edu", "gob", "gov", "govt", "gv", "net", "nhs", "or", "org", "sch",
];

/// Endings that say what kind of company it is, not which one.
const LEGAL_ENDINGS: &[&str] = &[
    "ab",
    "ag",
    "as",
    "bv",
    "co",
    "company",
    "corp",
    "corporation",
    "gmbh",
    "inc",
    "incorporated",
    "kg",
    "limited",
    "llc",
    "llp",
    "ltd",
    "nv",
    "oy",
    "plc",
    "pty",
    "sa",
    "sarl",
    "se",
    "spa",
    "srl",
];

/// How well an application fits a message. Greater is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Fit {
    /// The name was found, not only the domain.
    by_name: bool,
    /// Words in the company name: "Acme Health" beats "Acme".
    company_words: usize,
    /// Words of the role found in the subject; 0 when it is not there.
    role_words: usize,
}

/// The application a message is about, or `None` when there is no match or no
/// single best one.
pub(crate) fn best_match<'a>(
    reply: &Reply,
    applications: &'a [Application],
) -> Option<&'a Application> {
    let message = Message::new(reply);
    let mut best: Option<(Fit, &Application)> = None;
    let mut tied = false;
    for application in applications {
        let Some(fit) = message.fit(application) else {
            continue;
        };
        match &best {
            Some((top, _)) if fit < *top => {}
            Some((top, _)) if fit == *top => tied = true,
            _ => {
                best = Some((fit, application));
                tied = false;
            }
        }
    }
    best.filter(|_| !tied).map(|(_, application)| application)
}

/// True when going from `from` to `to` is progress. Closed stages are final.
pub(crate) fn moves_forward(from: Stage, to: Stage) -> bool {
    !from.is_closed() && (to.is_closed() || to as u8 > from as u8)
}

struct Message {
    sender: Vec<String>,
    subject: Vec<String>,
    domain: Option<String>,
}

impl Message {
    fn new(reply: &Reply) -> Self {
        Self {
            sender: sender_words(&reply.from_name),
            subject: words(&reply.subject),
            domain: own_domain(&reply.from_address),
        }
    }

    fn fit(&self, application: &Application) -> Option<Fit> {
        let company = company_words(&application.draft.company);
        if company.is_empty() {
            return None;
        }
        // "On" and "Go" are in ordinary text, so such a name needs its ending, as
        // in "On Ltd". The mail filter has the same rule.
        let name = [
            CompanyName::new(&application.draft.company),
            CompanyName::with_ending(&application.draft.company),
        ]
        .into_iter()
        .find(|name| !name.is_too_short());
        let by_name = name.is_some_and(|CompanyName(name)| {
            contains(&self.sender, &name) || contains(&self.subject, &name)
        });
        let by_domain = || self.domain.as_ref() == Some(&company.concat());
        if !by_name && !by_domain() {
            return None;
        }
        let role = words(&application.draft.role);
        let role_words = if contains(&self.subject, &role) {
            role.len()
        } else {
            0
        };
        Some(Fit {
            by_name,
            company_words: company.len(),
            role_words,
        })
    }
}

/// A company's name in the one form that every part of JobHelm compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanyName(Vec<String>);

impl CompanyName {
    /// The name without an ending such as "Ltd", as messages are matched.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self(company_words(name))
    }

    /// The name with its ending, for one that says too little without it.
    #[must_use]
    pub fn with_ending(name: &str) -> Self {
        Self(words(name))
    }

    /// True for one word of at most two letters, which ordinary text is full of.
    #[must_use]
    pub fn is_too_short(&self) -> bool {
        match self.0.as_slice() {
            [] => true,
            [word] => word.chars().count() <= 2,
            _ => false,
        }
    }
}

/// True when the text names one of the companies, as whole words.
#[must_use]
pub fn names_any(text: &str, companies: &[CompanyName]) -> bool {
    let text = words(text);
    companies.iter().any(|company| contains(&text, &company.0))
}

/// True when an address is at the own domain of one of the companies. Domains
/// that many employers or private people share never count.
#[must_use]
pub fn is_from_any(address: &str, companies: &[CompanyName]) -> bool {
    let Some(domain) = own_domain(address) else {
        return false;
    };
    companies.iter().any(|company| company.0.concat() == domain)
}

/// Lowercase words, split at anything that is not a letter or a digit.
pub(crate) fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace(['\'', '\u{2019}'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The sender's name, without "via Greenhouse" and the like at its end.
fn sender_words(name: &str) -> Vec<String> {
    let mut sender = words(name);
    if let [.., via, system] = sender.as_slice()
        && via == "via"
        && SHARED_DOMAINS.contains(&system.as_str())
    {
        sender.truncate(sender.len() - 2);
    }
    sender
}

/// The words that name a company, without endings such as "Ltd".
pub(crate) fn company_words(name: &str) -> Vec<String> {
    let mut company = words(name);
    while company.len() > 1
        && company
            .last()
            .is_some_and(|word| LEGAL_ENDINGS.contains(&word.as_str()))
    {
        company.pop();
    }
    company
}

/// The same text for every way of writing one company: "ACME, Inc." is "acme".
pub(crate) fn company_key(name: &str) -> String {
    company_words(name).join(" ")
}

/// True when `needle` appears in `haystack` as consecutive whole words.
fn contains(haystack: &[String], needle: &[String]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|part| part == needle)
}

/// The name an organisation registered: `acme` for `jobs@mail.acme.co.uk`.
/// `None` for shared domains.
fn own_domain(address: &str) -> Option<String> {
    let (_, domain) = address.rsplit_once('@')?;
    let domain = domain.trim().trim_end_matches('.').to_lowercase();
    let mut labels: Vec<&str> = domain.split('.').collect();
    let ending = labels.pop()?;
    if ending.len() == 2 && labels.len() > 1 && REGISTRY_NAMES.contains(labels.last()?) {
        labels.pop();
    }
    let name = labels.last()?.replace('-', "");
    (!name.is_empty() && !SHARED_DOMAINS.contains(&name.as_str())).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_registered_name() {
        for (address, expected) in [
            ("jobs@acme.example", Some("acme")),
            ("jobs@mail.acme.co.uk", Some("acme")),
            ("jobs@blue-harbor.example", Some("blueharbor")),
            ("jobs@co.uk", Some("co")),
            ("no-reply@us.greenhouse-mail.io", None),
            ("no-reply@hire.lever.co", None),
            ("someone@gmail.com", None),
            ("someone@yahoo.co.uk", None),
            ("someone@localhost", None),
            ("not an address", None),
        ] {
            assert_eq!(own_domain(address).as_deref(), expected, "{address}");
        }
    }

    #[test]
    fn stages_only_move_forward() {
        assert!(moves_forward(Stage::Saved, Stage::Applied));
        assert!(moves_forward(Stage::Applied, Stage::Offer));
        assert!(moves_forward(Stage::Offer, Stage::Rejected));
        assert!(!moves_forward(Stage::Interview, Stage::Applied));
        assert!(!moves_forward(Stage::Applied, Stage::Applied));
        for closed in [Stage::Accepted, Stage::Rejected, Stage::Withdrawn] {
            for to in Stage::ALL {
                assert!(!moves_forward(closed, to));
            }
        }
    }

    #[test]
    fn company_endings_are_ignored_but_never_the_whole_name() {
        assert_eq!(company_words("Acme Co. Ltd"), ["acme"]);
        assert_eq!(company_words("Limited"), ["limited"]);
        assert_eq!(company_words("  "), Vec::<String>::new());
    }
}
