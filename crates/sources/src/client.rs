//! A polite HTTPS client for public job boards.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jiff::{Timestamp, fmt::rfc2822};
use jobhelm_core::Posting;
use reqwest::header::{ACCEPT, HeaderMap, RETRY_AFTER};
use reqwest::{StatusCode, redirect};
use tokio::sync::Semaphore;
use url::Url;

use crate::{Board, SourceError, adapters, net};

const USER_AGENT: &str = concat!(
    "JobHelm/",
    env!("CARGO_PKG_VERSION"),
    " (+",
    env!("CARGO_PKG_REPOSITORY"),
    ")"
);

/// Requests in flight to one host.
const PER_HOST: usize = 2;
/// Tries for one request, the first included.
const TRIES: u32 = 3;
const MAX_REDIRECTS: usize = 5;
/// The largest answer read. The biggest real boards are near 15 MB.
const MAX_BODY: usize = 64 * 1024 * 1024;

/// What one read of a board found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardRead {
    /// The open postings, each listed once.
    pub postings: Vec<Posting>,
    /// True only when the board lists every open job and all of it was read
    /// and understood, so a posting that is missing has closed. Always false
    /// for a [feed](Board::is_feed).
    pub complete: bool,
    /// What went wrong although some postings were read: a later page failed,
    /// some postings could not be understood, or the list ended too soon. An
    /// employer's board without a problem is always `complete`.
    pub problem: Option<SourceError>,
}

/// Reads job boards: few requests at once, retries that back off, size and
/// time limits, and no address outside the public internet.
///
/// Keep one `Client` for the whole program, so its per-host limit covers every
/// read. It is `Send` and `Sync`, and a clone is cheap and shares the limit.
#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
    hosts: Arc<Mutex<HashMap<String, Arc<Semaphore>>>>,
    max_body: usize,
    /// Wait before the first retry; it doubles each time.
    pause: Duration,
    /// The longest wait a server may ask for before the read gives up.
    longest_pause: Duration,
    /// Tests send every request to this local server instead.
    #[cfg(test)]
    local: Option<Url>,
}

/// A failed try, and whether another could help.
struct Failure {
    error: SourceError,
    retry: bool,
    wait: Option<Duration>,
}

impl Client {
    /// A client with JobHelm's limits.
    pub fn new() -> Result<Self, SourceError> {
        let http = builder()
            .https_only(true)
            .dns_resolver(Arc::new(net::PublicOnly))
            // A proxy would resolve names itself and defeat the address check.
            .no_proxy()
            .build()
            .map_err(|error| SourceError::Setup {
                reason: error.to_string(),
            })?;
        Ok(Self {
            http,
            hosts: Arc::default(),
            max_body: MAX_BODY,
            pause: Duration::from_secs(1),
            longest_pause: Duration::from_mins(1),
            #[cfg(test)]
            local: None,
        })
    }

    /// Reads every posting on a board.
    ///
    /// `company` replaces the employer's name where a board does not give one,
    /// as Lever and Ashby do not. When a later page fails, the postings read so
    /// far are returned with the `problem`; when the first fails, the error is.
    pub async fn read(
        &self,
        board: &Board,
        company: Option<&str>,
    ) -> Result<BoardRead, SourceError> {
        board.validated()?;
        adapters::read(self, board, company).await
    }

    /// The description of one posting, for boards whose list leaves it out.
    ///
    /// Only SmartRecruiters does; every other board gives `None` without a
    /// request, because `Posting::description` already holds the text.
    /// A job that is gone fails with [`SourceError::JobClosed`].
    pub async fn description(
        &self,
        board: &Board,
        external_id: &str,
    ) -> Result<Option<String>, SourceError> {
        board.validated()?;
        adapters::description(self, board, external_id).await
    }

    /// The body of a successful answer.
    pub(crate) async fn get(&self, board: &Board, url: Url) -> Result<Vec<u8>, SourceError> {
        let host = url.host_str().unwrap_or_default().to_owned();
        #[cfg(test)]
        let url = self.to_local(url);
        let slots = Arc::clone(
            self.hosts
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(host.clone())
                .or_insert_with(|| Arc::new(Semaphore::new(PER_HOST))),
        );
        // Held through the waits below, so a busy host gets fewer requests, not more.
        let _slot = slots
            .acquire_owned()
            .await
            .map_err(|_| SourceError::Setup {
                reason: "the client is closing".to_owned(),
            })?;
        let mut pause = self.pause;
        let mut tries = 1;
        loop {
            let failure = match self.try_get(board, &host, url.clone()).await {
                Ok(body) => return Ok(body),
                Err(failure) => failure,
            };
            // Some busy services send "Retry-After: 0", which would only add to the load.
            let wait = failure.wait.unwrap_or_default().max(pause);
            if !failure.retry || tries == TRIES || wait > self.longest_pause {
                return Err(failure.error);
            }
            tokio::time::sleep(wait).await;
            pause *= 2;
            tries += 1;
        }
    }

    async fn try_get(&self, board: &Board, host: &str, url: Url) -> Result<Vec<u8>, Failure> {
        let broken = |error: &reqwest::Error| {
            let unsafe_redirect = error.is_redirect();
            Failure {
                error: if unsafe_redirect {
                    SourceError::UnsafeRedirect {
                        host: host.to_owned(),
                    }
                } else {
                    SourceError::Network {
                        host: host.to_owned(),
                        reason: reason(error).to_owned(),
                    }
                },
                retry: !unsafe_redirect,
                wait: None,
            }
        };
        let mut response = self
            .http
            .get(url)
            .header(ACCEPT, "application/json, application/rss+xml")
            .send()
            .await
            .map_err(|error| broken(&error))?;
        if !response.status().is_success() {
            return Err(refusal(board, host, response.status(), response.headers()));
        }
        let too_large = || Failure {
            error: SourceError::TooLarge {
                host: host.to_owned(),
            },
            retry: false,
            wait: None,
        };
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|error| broken(&error))? {
            if body.len() + chunk.len() > self.max_body {
                return Err(too_large());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .timeout(Duration::from_mins(3))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > MAX_REDIRECTS || !net::may_follow(attempt.url()) {
                attempt.error("refused redirect")
            } else {
                attempt.follow()
            }
        }))
}

fn reason(error: &reqwest::Error) -> &'static str {
    if error.is_timeout() {
        "it took too long to answer"
    } else if error.is_connect() {
        "the connection failed"
    } else {
        "the connection broke off"
    }
}

fn refusal(board: &Board, host: &str, status: StatusCode, headers: &HeaderMap) -> Failure {
    let host = host.to_owned();
    let wait = headers
        .get(RETRY_AFTER)
        .and_then(|value| retry_after(value.to_str().ok()?, Timestamp::now()));
    let error = match status {
        StatusCode::NOT_FOUND | StatusCode::GONE => SourceError::NotFound { board: board.key() },
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => SourceError::Refused { host },
        StatusCode::TOO_MANY_REQUESTS => SourceError::RateLimited {
            host,
            retry_after: wait,
        },
        _ => SourceError::Status {
            host,
            status: status.as_u16(),
            retry_after: wait.filter(|_| status.is_server_error()),
        },
    };
    Failure {
        error,
        retry: status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error(),
        wait,
    }
}

/// The longest wait believed. A service that asks for more is asked again daily.
const LONGEST_WAIT: Duration = Duration::from_hours(24);

/// Reads `Retry-After`: a number of seconds, or a date. `None` when it asks for
/// no wait at all.
fn retry_after(value: &str, now: Timestamp) -> Option<Duration> {
    let value = value.trim();
    let wait = if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
        // A number too large to hold is a very long wait, not a missing one.
        Duration::from_secs(value.parse().unwrap_or(u64::MAX))
    } else {
        let at = rfc2822::parse(value).ok()?.timestamp();
        Duration::try_from(at.duration_since(now)).ok()?
    };
    (!wait.is_zero()).then(|| wait.min(LONGEST_WAIT))
}

#[cfg(test)]
impl Client {
    /// A client that sends `https://host/path` to `<server>/host/path`, with short waits.
    pub(crate) fn local(server: Url) -> Self {
        Self {
            http: builder().no_proxy().build().unwrap(),
            hosts: Arc::default(),
            max_body: 256 * 1024,
            pause: Duration::from_millis(1),
            longest_pause: Duration::from_secs(1),
            local: Some(server),
        }
    }

    fn to_local(&self, url: Url) -> Url {
        let Some(mut local) = self.local.clone() else {
            return url;
        };
        local.set_path(&format!("/{}{}", url.host_str().unwrap(), url.path()));
        local.set_query(url.query());
        local
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_reads_seconds_and_dates() {
        let now: Timestamp = "2027-01-01T12:00:00Z".parse().unwrap();
        let day = Some(Duration::from_hours(24));
        for (value, wait) in [
            ("7", Some(Duration::from_secs(7))),
            (" 3600 ", Some(Duration::from_hours(1))),
            (
                "Fri, 01 Jan 2027 12:00:30 GMT",
                Some(Duration::from_secs(30)),
            ),
            // No more than a day is believed.
            ("86400", day),
            ("86401", day),
            ("99999999999999999999999999", day),
            ("Sat, 01 Jan 2028 12:00:00 GMT", day),
            // Nothing to wait for.
            ("0", None),
            ("Fri, 01 Jan 2027 11:00:00 GMT", None),
            ("Fri, 01 Jan 2027 12:00:00 GMT", None),
            ("-5", None),
            ("soon", None),
            ("", None),
        ] {
            assert_eq!(retry_after(value, now), wait, "{value}");
        }
    }

    #[test]
    fn a_client_is_shared_between_threads() {
        fn shared<T: Send + Sync + Clone + 'static>(_: &T) {}
        fn send<T: Send>(_: T) {}
        let client = Client::new().unwrap();
        shared(&client);
        send(client.read(&Board::Remotive, None));
    }
}
