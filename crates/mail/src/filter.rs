//! Which messages are about a job application, judged from headers alone.

use jobhelm_core::{CompanyName, is_from_any, names_any};

use crate::message::Head;
use crate::pattern::Pattern;

/// Applicant tracking, scheduling, and assessment services. Their mail is about
/// an application even when the subject does not say so.
const HIRING_SERVICES: &[&str] = &[
    "greenhouse.io",
    "greenhouse-mail.io",
    "lever.co",
    "ashbyhq.com",
    "myworkday.com",
    "myworkdayjobs.com",
    "workday.com",
    "icims.com",
    "smartrecruiters.com",
    "jobvite.com",
    "taleo.net",
    "oraclecloud.com",
    "successfactors.com",
    "successfactors.eu",
    "avature.net",
    "eightfold.ai",
    "workable.com",
    "workablemail.com",
    "recruitee.com",
    "bamboohr.com",
    "breezy.hr",
    "teamtailor.com",
    "jazzhr.com",
    "applytojob.com",
    "ultipro.com",
    "ukg.com",
    "phenompeople.com",
    "brassring.com",
    "rippling.com",
    "dover.com",
    "gem.com",
    "paradox.ai",
    "goodtime.io",
    "hackerrank.com",
    "hackerrankforwork.com",
    "codesignal.com",
    "codility.com",
    "hackerearth.com",
    "coderpad.io",
    "karat.com",
    "karat.io",
    "hirevue.com",
    "testgorilla.com",
    "criteriacorp.com",
    "modernhire.com",
    "pymetrics.ai",
    "wellfound.com",
    "welcometothejungle.com",
    "joinhandshake.com",
    "handshake-mail.com",
];

/// Services whose notifications borrow the same words and name employers, each
/// with its own name. Someone who applied to the service itself still gets its
/// mail.
const BULK_SENDERS: &[(&str, &str)] = &[
    ("linkedin.com", "LinkedIn"),
    ("github.com", "GitHub"),
    ("substack.com", "Substack"),
    ("medium.com", "Medium"),
    ("beehiiv.com", "beehiiv"),
];

/// LinkedIn sends everything from one domain; only these senders are about you.
const LINKEDIN_REPLIES: &[&str] = &[
    "jobs-noreply@linkedin.com",
    "inmail-hit-reply@linkedin.com",
    "hit-reply@linkedin.com",
];

static SUBJECT: Pattern = Pattern::new(
    r"\b(interview | assessment | coding\ challenge | take[-\ ]home | phone\ screen | super\ ?day | final\ round
    | next\ (steps? | round) | your\ (application | candidacy | interest)
    | application\ (to | for | received | submitted | status | update) | thank(s | \ you)\ for\ applying
    | job\ offer | offer\ letter | offer\ of\ employment | hiring\ (manager | team) | recruit(er | ing | ment)
    | talent\ acquisition | background\ check | right\ to\ represent)",
);

/// Bulk mail that borrows the same words. It only counts when an employer or a
/// hiring service sent it, and its subject is about an application too.
static BULK: Pattern = Pattern::new(
    r"newsletter | \bdigest\b | job\ alerts?\b | recommended\ jobs | jobs\ you\ may\ like
    | new\ jobs\ (for | in | at) | \bsave\ \d+% | \d+%\ off | \brun\ failed\b",
);

/// What is bulk mail from a stranger, and can be real from an employer.
static EVENT: Pattern = Pattern::new(
    r"webinar | \bmore\b.{0,40}\bjobs\b | career\ fair | upcoming\ events | \binterview\ workshops?\s*$",
);

/// Tracked companies, ready to look for.
pub(crate) struct Companies {
    all: Vec<CompanyName>,
    /// The names that are evidence in a text.
    telling: Vec<CompanyName>,
}

impl Companies {
    pub(crate) fn new(names: &[String]) -> Self {
        // Two-letter names match too much ordinary text to be evidence on their
        // own. "EY Ltd" still counts when all of it is there.
        let telling = names.iter().filter_map(|name| {
            [CompanyName::new(name), CompanyName::with_ending(name)]
                .into_iter()
                .find(|name| !name.is_too_short())
        });
        Self {
            all: names.iter().map(|name| CompanyName::new(name)).collect(),
            telling: telling.collect(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// True when a message names one of them, or comes from its own domain.
    pub(crate) fn are_behind(&self, head: &Head) -> bool {
        self.know(&head.from_address, &head.from_name, &head.subject)
    }

    /// Only the company of this name, if it is one of them.
    fn only(&self, name: &str) -> Self {
        let name = CompanyName::new(name);
        let same = |companies: &[CompanyName]| -> Vec<CompanyName> {
            let same = companies.iter().filter(|company| **company == name);
            same.cloned().collect()
        };
        Self {
            all: same(&self.all),
            telling: same(&self.telling),
        }
    }

    fn know(&self, from_address: &str, from_name: &str, subject: &str) -> bool {
        names_any(from_name, &self.telling)
            || names_any(subject, &self.telling)
            || is_from_any(from_address, &self.all)
    }
}

/// True when `domain` is one of the list, or is under one of them.
pub(crate) fn under(domain: &str, list: &[&str]) -> bool {
    list.iter().any(|known| {
        domain
            .strip_suffix(known)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}

/// Judges from the sender and subject whether a message is about a job
/// application. `companies` are the names of employers the user applied to.
///
/// Employers are recognised by name and by their own domain, as they are when a
/// reply is matched to an application. Names of one or two letters are ignored
/// in text, because they match ordinary words.
#[must_use]
pub fn is_job_mail(
    from_address: &str,
    from_name: &str,
    subject: &str,
    companies: &[String],
) -> bool {
    is_job(from_address, from_name, subject, &Companies::new(companies))
}

pub(crate) fn is_job(
    from_address: &str,
    from_name: &str,
    subject: &str,
    companies: &Companies,
) -> bool {
    let sender = from_address.trim().to_lowercase();
    let domain = sender.rsplit_once('@').map_or("", |(_, domain)| domain);
    let subject = subject.replace('\u{2019}', "'");
    if LINKEDIN_REPLIES.contains(&sender.as_str()) {
        return true;
    }
    let bulk_sender = BULK_SENDERS
        .iter()
        .find(|(host, _)| under(domain, &[*host]));
    let is_tracked = match bulk_sender {
        Some((_, service)) => companies.only(service).know(&sender, from_name, &subject),
        None => companies.know(&sender, from_name, &subject),
    };
    if bulk_sender.is_some() && !is_tracked {
        return false;
    }
    let from_employer = is_tracked || under(domain, HIRING_SERVICES);
    let about_application = SUBJECT.is_match(&subject);
    if BULK.is_match(&subject) {
        return from_employer && about_application;
    }
    from_employer || (about_application && !EVENT.is_match(&subject))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_compile() {
        assert!(SUBJECT.compiles() && BULK.compiles() && EVENT.compiles());
    }

    #[test]
    fn a_company_is_known_however_its_name_is_written() {
        for (company, name, subject) in [
            ("Northwind Ltd", "Northwind People", "Your documents"),
            ("Northwind", "Northwind GmbH", "Your documents"),
            ("Blue-Harbor", "Jo Bloggs", "Blue Harbor: your documents"),
            ("O'Brien Foods", "O\u{2019}Brien Foods", "Your documents"),
            ("EY Ltd", "EY Ltd", "Your documents"),
        ] {
            let companies = [company.to_owned()];
            let job = |name: &str, subject: &str| {
                is_job_mail("jo@mail.example", name, subject, &companies)
            };
            assert!(job(name, subject), "{company}");
            assert!(!job("Jo Bloggs", "Dinner at eight, ey"), "{company}");
        }
    }

    #[test]
    fn invitations_and_replies_are_not_lost_to_bulk_words() {
        let companies = ["Acme".to_owned()];
        let job = |address: &str, subject: &str| is_job_mail(address, "", subject, &companies);
        for (address, subject) in [
            (
                "no-reply@greenhouse.io",
                "You're invited to interview with Acme",
            ),
            (
                "jo@tiny.example",
                "You\u{2019}re invited to an interview on Tuesday",
            ),
            ("jo@acme.example", "Acme: tell us more about earlier jobs"),
            ("jo@acme.example", "Acme webinar for applicants"),
            (
                "no-reply@greenhouse.io",
                "Your application for Newsletter Editor",
            ),
        ] {
            assert!(job(address, subject), "{subject}");
        }
        for (address, subject) in [
            ("jo@shop.example", "You're invited to our summer sale"),
            ("jo@acme.example", "The Acme newsletter"),
            ("jo@school.example", "Webinar: interview tips"),
        ] {
            assert!(!job(address, subject), "{subject}");
        }
    }

    #[test]
    fn mail_from_a_tracked_employers_own_domain_is_job_mail() {
        let companies = [
            "Initech Ltd",
            "Blue Harbor",
            "GitHub",
            "LinkedIn",
            "Gmail",
            "Lever",
        ]
        .map(str::to_owned);
        let job = |address: &str, name: &str| {
            is_job_mail(address, name, "Tuesday at 10?", &companies)
        };
        for (address, name) in [
            ("jane@initech.example", "Jane Doe"),
            ("jane@mail.initech.co.uk", "Jane Doe"),
            ("jane@blue-harbor.example", "Jane Doe"),
            ("jane@github.com", "Jane Doe"),
            ("jane@linkedin.com", "Jane Doe, LinkedIn"),
        ] {
            assert!(job(address, name), "{address}");
        }
        for address in [
            "jane@notinitech.example",
            "jane@initech.evil.example",
            "jane@medium.com",
            // These domains belong to everyone.
            "jane@gmail.com",
            "jane@linkedin.com",
        ] {
            assert!(!job(address, "Jane Doe"), "{address}");
        }
        let untracked = is_job_mail("jane@initech.example", "Jane Doe", "Tuesday at 10?", &[]);
        assert!(!untracked);
    }

    #[test]
    fn notifications_that_name_a_tracked_employer_are_not_job_mail() {
        let companies = ["Acme".to_owned(), "GitHub, Inc.".to_owned()];
        let job = |address: &str, name: &str, subject: &str| {
            is_job_mail(address, name, subject, &companies)
        };
        for (address, name, subject) in [
            (
                "jobalerts@linkedin.com",
                "LinkedIn Job Alerts",
                "Acme is hiring a Staff Nurse",
            ),
            (
                "notifications@linkedin.com",
                "LinkedIn",
                "Sam Lee started a new position at Acme",
            ),
            ("news@substack.com", "The Acme Letter", "Acme in 2027"),
            ("noreply@medium.com", "Medium Daily", "Inside Acme"),
            ("acme@mail.beehiiv.com", "Acme Weekly", "Interview: Acme"),
        ] {
            assert!(!job(address, name, subject), "{address} {subject}");
        }
        assert!(job("jane@github.com", "Jane Doe", "Tuesday at 10?"));
        assert!(job("hr@acme.example", "Acme", "Your documents"));

        let only_acme = ["Acme".to_owned()];
        let subject = "[acme/website] Interview page (PR #12)";
        let pull_request = is_job_mail("noreply@github.com", "Sam Lee", subject, &only_acme);
        assert!(!pull_request);
    }

    #[test]
    fn what_counts_as_job_mail() {
        let companies = [
            "Acme".to_owned(),
            "AI".to_owned(),
            "M\u{fc}ller & S\u{f6}hne".to_owned(),
        ];
        let job = |address: &str, name: &str, subject: &str| {
            is_job_mail(address, name, subject, &companies)
        };
        for (address, name, subject) in [
            ("x@mail.greenhouse.io", "", "Hello"),
            ("X@MAIL.GREENHOUSE.IO", "", "Hello"),
            ("r@corp.example", "", "Your application for Nurse"),
            ("r@corp.example", "", "Job offer"),
            ("r@corp.example", "", "Invitation to interview"),
            ("jobs-noreply@linkedin.com", "", "Your application was sent"),
            ("hr@acme.example", "", "Acme: documents"),
            ("people@mail.example", "ACME People Team", "Documents"),
            (
                "hr@mueller.example",
                "",
                "Unterlagen, M\u{dc}LLER & S\u{d6}HNE",
            ),
        ] {
            assert!(job(address, name, subject), "{address} {subject}");
        }
        for (address, name, subject) in [
            ("jobalerts@linkedin.com", "", "Interview tips"),
            ("x@notgreenhouse.io", "", "Hello"),
            ("x@greenhouse.io.evil.example", "", "Hello"),
            ("n@github.com", "", "Interview run failed"),
            ("deals@shop.example", "", "40% off"),
            ("a@b.example", "", "12 more jobs like this"),
            (
                "a@b.example",
                "",
                "You\u{2019}re invited: interview workshop",
            ),
            ("news@greenhouse.io", "", "Job alert: 5 new roles"),
            ("a@b.example", "", "AI news"),
            ("a@b.example", "", "Acmeology weekly"),
            ("a@b.example", "", "Dinner"),
            ("", "", ""),
        ] {
            assert!(!job(address, name, subject), "{address} {subject}");
        }
    }
}
