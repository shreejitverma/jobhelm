//! Which messages are about a job application, judged from headers alone.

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

/// Services whose notifications borrow the same words.
const BULK_SENDERS: &[&str] = &["github.com", "substack.com", "medium.com", "beehiiv.com"];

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

/// Bulk mail that borrows the same words.
static BULK: Pattern = Pattern::new(
    r"newsletter | webinar | \bdigest\b | job\ alerts?\b | recommended\ jobs | jobs\ you\ may\ like
    | new\ jobs\ (for | in | at) | \bmore\b.{0,40}\bjobs\b | career\ fair | upcoming\ events | you'?re\ invited
    | \bsave\ \d+% | \d+%\ off | \brun\ failed\b",
);

/// The names of tracked companies, ready to look for.
pub(crate) struct Companies(Vec<String>);

impl Companies {
    pub(crate) fn new(names: &[String]) -> Self {
        // Two-letter names match too much ordinary text to be evidence on their own.
        let names = names.iter().map(|name| name.trim().to_lowercase());
        Self(names.filter(|name| name.chars().count() > 2).collect())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// True when the sender's name or the subject holds one of the names.
    pub(crate) fn named_in_head(&self, head: &Head) -> bool {
        self.named_in(&head.from_name) || self.named_in(&head.subject)
    }

    /// True when a name stands in the text as whole words.
    fn named_in(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        self.0.iter().any(|name| {
            text.match_indices(name.as_str()).any(|(at, _)| {
                let before = text[..at].chars().next_back();
                let after = text[at + name.len()..].chars().next();
                !before.is_some_and(char::is_alphanumeric)
                    && !after.is_some_and(char::is_alphanumeric)
            })
        })
    }
}

fn under(domain: &str, list: &[&str]) -> bool {
    list.iter().any(|known| {
        domain
            .strip_suffix(known)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}

/// Judges from the sender and subject whether a message is about a job
/// application. `companies` are the names of employers the user applied to.
///
/// Names of one or two letters are ignored, because they match ordinary words.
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
    if under(domain, &["linkedin.com"]) || under(domain, BULK_SENDERS) || BULK.is_match(&subject) {
        return false;
    }
    under(domain, HIRING_SERVICES)
        || SUBJECT.is_match(&subject)
        || companies.named_in(from_name)
        || companies.named_in(&subject)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_compile() {
        assert!(SUBJECT.compiles() && BULK.compiles());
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
