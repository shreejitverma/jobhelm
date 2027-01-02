//! Which board to read, and how people refer to it.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::SourceError;

/// A public job board.
///
/// In JSON, and in the database, a board is its [`key`](Self::key).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
#[non_exhaustive]
pub enum Board {
    /// An employer's board on Greenhouse.
    Greenhouse {
        /// The employer's name in the board's address.
        slug: String,
    },
    /// An employer's board on Lever, in its global or European region.
    Lever {
        /// The employer's name in the board's address.
        slug: String,
    },
    /// An employer's board on Ashby.
    Ashby {
        /// The employer's name in the board's address.
        slug: String,
    },
    /// An employer's board on Workable.
    Workable {
        /// The employer's name in the board's address.
        slug: String,
    },
    /// An employer's board on SmartRecruiters.
    SmartRecruiters {
        /// The employer's name in the board's address.
        slug: String,
    },
    /// An employer's board on Recruitee.
    ///
    /// Recruitee stops answering without the employer's own token on
    /// 10 February 2027; from then on reads fail with [`SourceError::Refused`].
    Recruitee {
        /// The employer's name in the board's address.
        slug: String,
    },
    /// An employer's career site on Teamtailor.
    Teamtailor {
        /// The employer's name in the site's address.
        slug: String,
    },
    /// Remote jobs from Remotive.
    Remotive,
    /// Jobs in Germany and remote jobs from Arbeitnow.
    Arbeitnow,
    /// Remote jobs from Jobicy.
    Jobicy,
}

impl Board {
    /// The board a careers link belongs to, or `None` when JobHelm cannot read it.
    ///
    /// Accepts links to a board or to one of its postings, with or without
    /// `https://`, and also a board [`key`](Self::key).
    #[must_use]
    pub fn from_url(url: &str) -> Option<Self> {
        let text = url.trim();
        if let Some(board) = Self::from_key(text) {
            return Some(board.normalized());
        }
        let url = if text.contains("://") {
            Url::parse(text).ok()?
        } else {
            Url::parse(&format!("https://{text}")).ok()?
        };
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let Some(Host::Domain(host)) = url.host() else {
            return None;
        };
        let host = host.strip_prefix("www.").unwrap_or(host);
        // Ashby names may hold spaces, which links write as %20.
        let path: Vec<String> = url
            .path_segments()?
            .map(percent_decode)
            .filter(|s| !s.is_empty())
            .collect();
        let part = |index: usize| path.get(index).map(String::as_str);
        let (service, slug) = match host {
            "remotive.com" => return Some(Self::Remotive),
            "arbeitnow.com" => return Some(Self::Arbeitnow),
            "jobicy.com" => return Some(Self::Jobicy),
            "boards.greenhouse.io"
            | "job-boards.greenhouse.io"
            | "boards.eu.greenhouse.io"
            | "job-boards.eu.greenhouse.io" => {
                let embedded = url
                    .query_pairs()
                    .find(|(name, _)| name == "for")
                    .map(|(_, value)| value);
                let slug = if part(0) == Some("embed") {
                    embedded?.into_owned()
                } else {
                    part(0)?.to_owned()
                };
                ("greenhouse", slug)
            }
            "boards-api.greenhouse.io" if part(1) == Some("boards") => {
                ("greenhouse", part(2)?.to_owned())
            }
            "jobs.lever.co" | "jobs.eu.lever.co" => ("lever", part(0)?.to_owned()),
            "api.lever.co" | "api.eu.lever.co" if part(1) == Some("postings") => {
                ("lever", part(2)?.to_owned())
            }
            "jobs.ashbyhq.com" => ("ashby", part(0)?.to_owned()),
            "api.ashbyhq.com" if part(1) == Some("job-board") => ("ashby", part(2)?.to_owned()),
            // `/j/CODE` is a short link that does not name the employer.
            "apply.workable.com" if !matches!(part(0), Some("j" | "api")) => {
                ("workable", part(0)?.to_owned())
            }
            "careers.smartrecruiters.com" | "jobs.smartrecruiters.com" => {
                ("smartrecruiters", smartrecruiters_name(&path)?)
            }
            // The rest of this host is SmartRecruiters' own site, but old links
            // to postings, as in `/Acme/7440001-nurse`, still work.
            "smartrecruiters.com" if part(1)?.starts_with(|c: char| c.is_ascii_digit()) => {
                ("smartrecruiters", part(0)?.to_owned())
            }
            "api.smartrecruiters.com" if part(1) == Some("companies") => {
                ("smartrecruiters", part(2)?.to_owned())
            }
            _ => employer_subdomain(host)?,
        };
        Self::hosted(service, slug).map(Self::normalized)
    }

    /// The board with this [`key`](Self::key): its exact inverse. `None` when
    /// the text is not the key of a board JobHelm can read.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "remotive" => Some(Self::Remotive),
            "arbeitnow" => Some(Self::Arbeitnow),
            "jobicy" => Some(Self::Jobicy),
            _ => {
                let (service, slug) = key.split_once(':')?;
                Self::hosted(service, slug.to_owned())
            }
        }
    }

    /// An employer's board on a service, when the name is one it could have.
    fn hosted(service: &str, slug: String) -> Option<Self> {
        let board = match service {
            "greenhouse" => Self::Greenhouse { slug },
            "lever" => Self::Lever { slug },
            "ashby" => Self::Ashby { slug },
            "workable" => Self::Workable { slug },
            "smartrecruiters" => Self::SmartRecruiters { slug },
            "recruitee" => Self::Recruitee { slug },
            "teamtailor" => Self::Teamtailor { slug },
            _ => return None,
        };
        board.validated().is_ok().then_some(board)
    }

    /// Every service but Lever ignores letter case in names, so that one
    /// employer's links do not become two boards.
    fn normalized(mut self) -> Self {
        match &mut self {
            Self::Greenhouse { slug }
            | Self::Ashby { slug }
            | Self::Workable { slug }
            | Self::SmartRecruiters { slug }
            | Self::Recruitee { slug }
            | Self::Teamtailor { slug } => *slug = slug.to_lowercase(),
            Self::Lever { .. } | Self::Remotive | Self::Arbeitnow | Self::Jobicy => {}
        }
        self
    }

    /// A short stable name, such as `greenhouse:acme` or `remotive`.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::Greenhouse { slug } => format!("greenhouse:{slug}"),
            Self::Lever { slug } => format!("lever:{slug}"),
            Self::Ashby { slug } => format!("ashby:{slug}"),
            Self::Workable { slug } => format!("workable:{slug}"),
            Self::SmartRecruiters { slug } => format!("smartrecruiters:{slug}"),
            Self::Recruitee { slug } => format!("recruitee:{slug}"),
            Self::Teamtailor { slug } => format!("teamtailor:{slug}"),
            Self::Remotive => "remotive".to_owned(),
            Self::Arbeitnow => "arbeitnow".to_owned(),
            Self::Jobicy => "jobicy".to_owned(),
        }
    }

    /// The service's name, to show as the source of its postings.
    ///
    /// Remotive, Arbeitnow, and Jobicy ask for this credit next to a link to
    /// the posting on their site, which is what `Posting::url` holds.
    #[must_use]
    pub fn service(&self) -> &'static str {
        match self {
            Self::Greenhouse { .. } => "Greenhouse",
            Self::Lever { .. } => "Lever",
            Self::Ashby { .. } => "Ashby",
            Self::Workable { .. } => "Workable",
            Self::SmartRecruiters { .. } => "SmartRecruiters",
            Self::Recruitee { .. } => "Recruitee",
            Self::Teamtailor { .. } => "Teamtailor",
            Self::Remotive => "Remotive",
            Self::Arbeitnow => "Arbeitnow",
            Self::Jobicy => "Jobicy",
        }
    }

    /// True for a feed of recent jobs rather than an employer's full list.
    ///
    /// A job that leaves a feed may still be open, so reads of a feed are
    /// never `complete`. That is normal, not a failure to report.
    #[must_use]
    pub const fn is_feed(&self) -> bool {
        matches!(self, Self::Remotive | Self::Arbeitnow | Self::Jobicy)
    }

    /// The shortest time to leave between two reads.
    ///
    /// Remotive allows four reads a day; the others update about hourly.
    #[must_use]
    pub const fn min_interval(&self) -> Duration {
        match self {
            Self::Remotive => Duration::from_hours(6),
            _ => Duration::from_hours(1),
        }
    }

    /// The employer's name in the board's address, for boards that have one.
    pub(crate) fn slug(&self) -> Option<&str> {
        match self {
            Self::Greenhouse { slug }
            | Self::Lever { slug }
            | Self::Ashby { slug }
            | Self::Workable { slug }
            | Self::SmartRecruiters { slug }
            | Self::Recruitee { slug }
            | Self::Teamtailor { slug } => Some(slug),
            Self::Remotive | Self::Arbeitnow | Self::Jobicy => None,
        }
    }

    /// Checks the name, so it can only ever be one part of a request's address.
    pub(crate) fn validated(&self) -> Result<(), SourceError> {
        let Some(slug) = self.slug() else {
            return Ok(());
        };
        let allowed = |c: char| match self {
            // Part of a host name.
            Self::Recruitee { .. } | Self::Teamtailor { .. } => {
                c.is_ascii_alphanumeric() || c == '-'
            }
            Self::Ashby { .. } => c.is_alphanumeric() || " -_.&+'".contains(c),
            _ => c.is_ascii_alphanumeric() || "-_.".contains(c),
        };
        let valid = (1..=100).contains(&slug.len())
            && slug.starts_with(char::is_alphanumeric)
            && slug.ends_with(|c: char| c.is_alphanumeric() || c == '.')
            && !slug.contains("..")
            && slug.chars().all(allowed);
        if valid {
            Ok(())
        } else {
            Err(SourceError::InvalidSlug {
                slug: crate::text::one_line(slug),
            })
        }
    }
}

impl fmt::Display for Board {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.key())
    }
}

impl From<Board> for String {
    fn from(board: Board) -> Self {
        board.key()
    }
}

impl TryFrom<String> for Board {
    type Error = SourceError;

    fn try_from(key: String) -> Result<Self, SourceError> {
        Self::from_key(&key).ok_or_else(|| SourceError::InvalidSlug {
            slug: crate::text::one_line(&key),
        })
    }
}

/// The service and employer of a host such as `acme.recruitee.com`. Hosts that
/// the services keep for themselves are not employers.
fn employer_subdomain(host: &str) -> Option<(&'static str, String)> {
    let (slug, domain) = host.split_once('.')?;
    let (service, reserved): (_, &[&str]) = match domain {
        "workable.com" => (
            "workable",
            &[
                "apply",
                "blog",
                "developers",
                "engineering",
                "help",
                "id",
                "jobs",
                "resources",
                "status",
            ],
        ),
        "recruitee.com" => (
            "recruitee",
            &["api", "app", "auth", "blog", "careers", "docs", "support"],
        ),
        "teamtailor.com" => (
            "teamtailor",
            &[
                "api", "app", "au", "docs", "na", "partner", "status", "support",
            ],
        ),
        _ => return None,
    };
    (!reserved.contains(&slug)).then(|| (service, slug.to_owned()))
}

/// The employer in the path of a SmartRecruiters link. Pages for applying and
/// referring, and postings hidden from search, have words before the name.
fn smartrecruiters_name(path: &[String]) -> Option<String> {
    let mut parts = path.iter().map(String::as_str);
    let name = match parts.next()? {
        // `/oneclick-ui/company/Acme/publication/ID`
        "oneclick-ui" | "external-referrals" => parts
            .find(|part| *part == "company")
            .and_then(|_| parts.next())?,
        // `/ni/Acme/ID-nurse`
        "ni" => parts.next()?,
        // A search across all employers.
        "sr-jobs" => return None,
        name => name,
    };
    Some(name.to_owned())
}

/// Decodes `%XX`. Anything malformed stays as it is and then fails validation.
fn percent_decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        let hex = (byte == b'%')
            .then(|| bytes.get(i + 1..i + 3))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        if let Some(decoded) = hex {
            out.push(decoded);
            i += 3;
        } else {
            out.push(byte);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_careers_link_names_its_board() {
        for (link, key) in [
            ("https://boards.greenhouse.io/acme", "greenhouse:acme"),
            (
                "https://job-boards.greenhouse.io/Acme/jobs/4012345?gh_src=x",
                "greenhouse:acme",
            ),
            (
                "https://boards.greenhouse.io/embed/job_board?for=acme&b=1",
                "greenhouse:acme",
            ),
            (
                "https://boards-api.greenhouse.io/v1/boards/acme/jobs",
                "greenhouse:acme",
            ),
            ("jobs.lever.co/Acme-Co/6ed76ce8/apply", "lever:Acme-Co"),
            ("https://jobs.eu.lever.co/acme", "lever:acme"),
            (
                "https://api.lever.co/v0/postings/acme?mode=json",
                "lever:acme",
            ),
            (
                "https://jobs.ashbyhq.com/Acme%20Care/123",
                "ashby:acme care",
            ),
            ("  https://jobs.ashbyhq.com/acme.com  ", "ashby:acme.com"),
            ("https://apply.workable.com/acme/j/ABC123/", "workable:acme"),
            ("https://acme.workable.com/jobs/1", "workable:acme"),
            (
                "https://careers.smartrecruiters.com/AcmeGroup",
                "smartrecruiters:acmegroup",
            ),
            (
                "https://jobs.smartrecruiters.com/AcmeGroup/7440-nurse",
                "smartrecruiters:acmegroup",
            ),
            ("https://acme.recruitee.com/o/teacher", "recruitee:acme"),
            (
                "https://acme-clinic.teamtailor.com/jobs/123-nurse",
                "teamtailor:acme-clinic",
            ),
            (
                "https://job-boards.eu.greenhouse.io/acme/jobs/1",
                "greenhouse:acme",
            ),
            ("http://www.arbeitnow.com/jobs", "arbeitnow"),
            ("https://remotive.com/remote-jobs", "remotive"),
            ("https://jobicy.com/", "jobicy"),
            ("greenhouse:acme", "greenhouse:acme"),
            ("remotive", "remotive"),
        ] {
            assert_eq!(
                Board::from_url(link).map(|b| b.key()).as_deref(),
                Some(key),
                "{link}"
            );
        }
    }

    /// Pages for applying, embedded boards, and pages in another language have
    /// other words in their links. These shapes were seen on live pages on
    /// 1 January 2027.
    #[test]
    fn apply_embedded_and_translated_links_name_the_same_employer() {
        for (link, key) in [
            (
                "https://jobs.smartrecruiters.com/oneclick-ui/company/AcmeGroup/publication/e172bbfe-7277?dcr_ci=AcmeGroup",
                "smartrecruiters:acmegroup",
            ),
            (
                "https://jobs.smartrecruiters.com/external-referrals/company/AcmeGroup/publication/e172bbfe-7277",
                "smartrecruiters:acmegroup",
            ),
            (
                "https://jobs.smartrecruiters.com/ni/AcmeGroup/e172bbfe-7277-nurse",
                "smartrecruiters:acmegroup",
            ),
            (
                "https://jobs.smartrecruiters.com/AcmeGroup/7440-nurse?oga=true",
                "smartrecruiters:acmegroup",
            ),
            (
                "https://www.smartrecruiters.com/AcmeGroup/7440-nurse",
                "smartrecruiters:acmegroup",
            ),
            (
                "https://careers.smartrecruiters.com/AcmeGroup/fr",
                "smartrecruiters:acmegroup",
            ),
            (
                "https://boards.greenhouse.io/embed/job_board/js?for=acme",
                "greenhouse:acme",
            ),
            (
                "https://job-boards.greenhouse.io/embed/job_app?for=acme&token=8412250",
                "greenhouse:acme",
            ),
            ("https://jobs.lever.co/acme/6ed76ce8/apply", "lever:acme"),
            (
                "https://jobs.ashbyhq.com/acme/d3bc1ced/application",
                "ashby:acme",
            ),
            (
                "https://jobs.ashbyhq.com/acme/embed?version=2",
                "ashby:acme",
            ),
            (
                "https://apply.workable.com/acme/j/ABC123/apply/?lng=de",
                "workable:acme",
            ),
            // An employer really has this name, so it is no language prefix.
            ("https://apply.workable.com/en/", "workable:en"),
            (
                "https://acme.recruitee.com/l/en/o/teacher/c/new",
                "recruitee:acme",
            ),
            (
                "https://acme.teamtailor.com/sv/jobs/123-nurse/applications/new",
                "teamtailor:acme",
            ),
        ] {
            assert_eq!(
                Board::from_url(link).map(|b| b.key()).as_deref(),
                Some(key),
                "{link}"
            );
        }
    }

    #[test]
    fn other_links_are_refused() {
        for link in [
            "",
            "https://jobs.smartrecruiters.com/",
            "https://jobs.smartrecruiters.com/?company=AcmeGroup",
            "https://jobs.smartrecruiters.com/oneclick-ui/",
            "https://jobs.smartrecruiters.com/oneclick-ui/company/",
            "https://jobs.smartrecruiters.com/ni/",
            "https://jobs.smartrecruiters.com/sr-jobs/search",
            "https://www.smartrecruiters.com/recruiting-software/",
            "https://www.smartrecruiters.com/product/career-website/",
            "https://job-boards.greenhouse.io/embed/job_app?token=8412250",
            "https://app.recruitee.com/",
            "https://app.teamtailor.com/companies/1/dashboard",
            "https://developers.workable.com/acme",
            "https://jobs.workable.com/view/123/nurse-at-acme",
            "acme",
            "https://www.linkedin.com/jobs/view/1",
            "https://indeed.com/acme",
            "https://boards.greenhouse.io/",
            "https://boards.greenhouse.io/embed/job_board",
            "https://apply.workable.com/j/ABC123",
            "https://evil.example/boards.greenhouse.io/acme",
            "https://boards.greenhouse.io.evil.example/acme",
            "https://boards.greenhouse.io@evil.example/acme",
            "https://user:pw@jobs.lever.co/acme",
            "ftp://jobs.lever.co/acme",
            "https://jobs.lever.co/..%2f..%2fv1",
            "https://jobs.lever.co/a%00b",
            "https://jobs.lever.co/a%2Fb",
            "https://jobs.lever.co/%ff",
            "https://a.b.recruitee.com/",
            "https://127.0.0.1/acme",
            "javascript:alert(1)",
            "greenhouse:",
            "greenhouse:../x",
            "recruitee:evil.example/",
            "recruitee:a.b",
            "monster:acme",
        ] {
            assert_eq!(Board::from_url(link), None, "{link}");
        }
    }

    #[test]
    fn a_board_is_its_key_in_json() {
        let board = Board::Lever {
            slug: "Acme".to_owned(),
        };
        let json = serde_json::to_string(&board).unwrap();
        assert_eq!(json, "\"lever:Acme\"");
        assert_eq!(serde_json::from_str::<Board>(&json).unwrap(), board);
        assert!(serde_json::from_str::<Board>("\"lever:a/b\"").is_err());
    }

    #[test]
    fn a_key_leads_back_to_the_same_board() {
        let slug = |slug: &str| slug.to_owned();
        for board in [
            Board::Greenhouse { slug: slug("acme") },
            // Exact, letter case included, even where links are normalized.
            Board::Greenhouse { slug: slug("Acme") },
            Board::Lever {
                slug: slug("Acme-Co"),
            },
            Board::Ashby {
                slug: slug("acme care & co."),
            },
            Board::Workable { slug: slug("acme") },
            Board::SmartRecruiters {
                slug: slug("AcmeGroup1"),
            },
            Board::Recruitee { slug: slug("acme") },
            Board::Teamtailor {
                slug: slug("acme-1694"),
            },
            Board::Remotive,
            Board::Arbeitnow,
            Board::Jobicy,
        ] {
            assert_eq!(
                Board::from_key(&board.key()),
                Some(board.clone()),
                "{board}"
            );
        }
        for key in [
            "",
            "acme",
            "Remotive",
            "remotive:",
            "greenhouse",
            "greenhouse:",
            "greenhouse:a/b",
            " lever:a",
            "monster:a",
        ] {
            assert_eq!(Board::from_key(key), None, "{key}");
        }
        assert_eq!(
            Board::from_url("greenhouse:Acme")
                .map(|b| b.key())
                .as_deref(),
            Some("greenhouse:acme")
        );
    }

    #[test]
    fn a_hand_made_board_is_still_checked() {
        for slug in [
            "",
            "a/b",
            "a?b",
            "a#b",
            "a@b",
            "a:1",
            "..",
            "-a",
            &"a".repeat(101),
        ] {
            let board = Board::Recruitee {
                slug: slug.to_owned(),
            };
            assert!(board.validated().is_err(), "{slug}");
        }
    }
}
