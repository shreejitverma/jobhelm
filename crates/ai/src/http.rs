//! Sending a request: limits, retries, and errors that say what to do.

use crate::provider::is_loopback;
use crate::{AiError, ApiKey};
use reqwest::header::{HeaderMap, HeaderValue, RETRY_AFTER};
use reqwest::{Client, StatusCode, redirect};
use serde_json::Value;
use std::time::Duration;
use url::Url;

/// Most of an answer that is read. The longest useful one is well under 200 KB.
const MAX_REPLY_BYTES: usize = 4 * 1024 * 1024;
const RETRIES: u32 = 2;
/// Waiting longer than this is for the user to decide.
const LONGEST_WAIT: Duration = Duration::from_secs(20);

/// How long things may take.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timing {
    /// For one question, with every retry.
    pub total: Duration,
    /// Before the first retry; each further one waits twice as long.
    pub pause: Duration,
}

/// An HTTP client with the user's key.
pub(crate) struct Connection {
    client: Client,
    key: Option<ApiKey>,
    /// Where the server is on this computer, when it is.
    local: Option<String>,
    pub(crate) timing: Timing,
}

/// A refusal, as the provider describes it. It is used to choose an error, and never shown.
pub(crate) struct Refusal {
    pub status: StatusCode,
    /// `error.type`, `error.code`, and the code inside `error.details`, joined.
    pub codes: String,
    pub message: String,
}

/// What came back.
pub(crate) enum Answer {
    Accepted(Value),
    Refused(Refusal),
}

impl Connection {
    pub(crate) fn new(key: Option<ApiKey>, endpoint: &Url) -> Result<Self, AiError> {
        if key
            .as_ref()
            .is_some_and(|key| HeaderValue::from_str(key.expose().trim()).is_err())
        {
            return Err(AiError::BadKey);
        }
        let is_local = is_loopback(endpoint);
        let mut builder = Client::builder()
            .user_agent(concat!("JobHelm/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            // A redirect could carry the CV and the key to another place.
            .redirect(redirect::Policy::none());
        if is_local {
            builder = builder.no_proxy();
        }
        Ok(Self {
            client: builder.build().map_err(|_| AiError::Unreachable)?,
            key,
            local: is_local.then(|| endpoint.origin().ascii_serialization()),
            // A model on a laptop can take several minutes, and a hosted one thinks for a while.
            timing: Timing {
                total: Duration::from_secs(if is_local { 900 } else { 300 }),
                pause: Duration::from_secs(1),
            },
        })
    }

    pub(crate) fn is_local(&self) -> bool {
        self.local.is_some()
    }

    /// The key as a header value that `Debug` does not show.
    pub(crate) fn key_header(&self, prefix: &str) -> Result<Option<HeaderValue>, AiError> {
        self.key
            .as_ref()
            .map(|key| {
                let mut value = HeaderValue::from_str(&format!("{prefix}{}", key.expose().trim()))
                    .map_err(|_| AiError::BadKey)?;
                value.set_sensitive(true);
                Ok(value)
            })
            .transpose()
    }

    /// Sends `body`, and tries again when the trouble may pass.
    pub(crate) async fn post(
        &self,
        url: &Url,
        headers: &HeaderMap,
        body: &Value,
    ) -> Result<Answer, AiError> {
        let mut pause = self.timing.pause;
        for attempt in 0.. {
            let response = self
                .client
                .post(url.clone())
                .headers(headers.clone())
                .json(body)
                .send()
                .await
                .map_err(|error| self.failure(&error))?;
            let status = response.status();
            let asked = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|value| value.to_str().ok()?.trim().parse().ok())
                .map(Duration::from_secs);
            let reply = self.read(response).await?;
            if status.is_success() {
                // A web page with status 200 is not an AI service.
                return serde_json::from_slice(&reply)
                    .map(Answer::Accepted)
                    .map_err(|_| AiError::WrongAddress);
            }
            if status.is_redirection() {
                return Err(AiError::WrongAddress);
            }
            let refusal = Refusal::new(status, &reply);
            let wait = asked.unwrap_or(pause);
            let may_pass = (status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error())
                && !refusal.is_about_credit();
            if !may_pass || attempt >= RETRIES || wait > LONGEST_WAIT {
                return Ok(Answer::Refused(refusal));
            }
            tokio::time::sleep(wait).await;
            pause *= 2;
        }
        Err(AiError::ServiceDown)
    }

    async fn read(&self, mut response: reqwest::Response) -> Result<Vec<u8>, AiError> {
        let mut out = Vec::new();
        while let Some(part) = response
            .chunk()
            .await
            .map_err(|error| self.failure(&error))?
        {
            if out.len() + part.len() > MAX_REPLY_BYTES {
                return Err(AiError::BadReply);
            }
            out.extend_from_slice(&part);
        }
        Ok(out)
    }

    fn failure(&self, error: &reqwest::Error) -> AiError {
        match &self.local {
            _ if error.is_timeout() && !error.is_connect() => AiError::TimedOut,
            Some(address) => AiError::LocalServerDown {
                address: address.clone(),
            },
            None => AiError::Unreachable,
        }
    }

    /// Stops a whole question when its time is up.
    pub(crate) async fn in_time<T>(
        &self,
        work: impl Future<Output = Result<T, AiError>>,
    ) -> Result<T, AiError> {
        tokio::time::timeout(self.timing.total, work)
            .await
            .unwrap_or(Err(AiError::TimedOut))
    }
}

impl Refusal {
    fn new(status: StatusCode, body: &[u8]) -> Self {
        let body: Value = serde_json::from_slice(body).unwrap_or_default();
        let error = &body["error"];
        let codes = [
            &error["type"],
            &error["code"],
            &error["details"]["error_code"],
        ]
        .iter()
        .filter_map(|code| code.as_str())
        .collect::<Vec<_>>()
        .join(" ");
        let message = error["message"].as_str().or_else(|| error.as_str());
        Self {
            status,
            codes,
            message: message.unwrap_or_default().to_lowercase(),
        }
    }

    fn is_about_credit(&self) -> bool {
        self.status == StatusCode::PAYMENT_REQUIRED
            || ["billing_error", "insufficient_quota", "enforced_spend_limit_reached"]
                .iter()
                .any(|code| self.codes.contains(code))
            // Anthropic can report this as a plain invalid request. If the wording changes,
            // only this clearer message is lost.
            || self.message.contains("credit balance")
    }

    /// True when the request itself was not liked, so that a simpler one may work.
    pub(crate) fn is_about_the_request(&self) -> bool {
        matches!(self.status.as_u16(), 400 | 422)
            && matches!(self.error("", false), AiError::Rejected { .. })
    }

    /// The error to show.
    pub(crate) fn error(&self, model: &str, is_local: bool) -> AiError {
        let names_model = self.codes.contains("model_not_found")
            || (self.message.contains("model") && self.message.contains("not found"));
        let unknown = || {
            let model = model.to_owned();
            if is_local {
                AiError::ModelNotInstalled { model }
            } else {
                AiError::UnknownModel { model }
            }
        };
        match self.status.as_u16() {
            _ if self.is_about_credit() => AiError::NoCredit,
            401 => AiError::BadKey,
            403 => AiError::NotAllowed,
            404 if names_model || self.codes.contains("not_found_error") => unknown(),
            404 | 405 => AiError::WrongAddress,
            400 if names_model => unknown(),
            400 if self.codes.contains("context_length_exceeded")
                || self.message.contains("prompt is too long") =>
            {
                AiError::TooLong
            }
            408 => AiError::TimedOut,
            413 => AiError::TooLong,
            429 => AiError::RateLimited,
            500.. => AiError::ServiceDown,
            status => AiError::Rejected { status },
        }
    }
}
