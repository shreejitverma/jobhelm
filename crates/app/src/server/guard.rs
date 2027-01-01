//! Keeps other websites and other computers out.
//!
//! Any page open in the browser can send requests to a local server. So every
//! request must name this computer as its host, which stops a foreign domain
//! that was pointed here (DNS rebinding). A request that changes something
//! must also carry a header that other sites cannot add without permission,
//! which JobHelm never gives, and must come from JobHelm's own page. Nor may
//! another site start a request for data: opening a job can fetch its
//! description and save it.

use axum::{
    extract::Request,
    http::{HeaderMap, HeaderName, HeaderValue, Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{Kind, Problem};

/// The header that JobHelm's own page sends with every change.
const MARK: &str = "x-jobhelm";

/// Where the browser says a request was started. No page can change it.
const SITE: &str = "sec-fetch-site";

/// Headers on every response. The page may load nothing from anywhere else, and
/// no other page may show it in a frame or read from it.
const HEADERS: [(HeaderName, &str); 6] = [
    (
        header::CONTENT_SECURITY_POLICY,
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         font-src 'self'; connect-src 'self'; manifest-src 'self'; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'",
    ),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::X_FRAME_OPTIONS, "DENY"),
    (header::REFERRER_POLICY, "same-origin"),
    (
        HeaderName::from_static("cross-origin-resource-policy"),
        "same-origin",
    ),
    (
        HeaderName::from_static("cross-origin-opener-policy"),
        "same-origin",
    ),
];

/// Answers only requests from JobHelm's own page on this computer.
pub(super) async fn check(request: Request, next: Next) -> Response {
    let is_data = is_data(&request);
    let mut response = match refusal(&request) {
        Some(problem) => problem.into_response(),
        None => next.run(request).await,
    };
    for (name, value) in HEADERS {
        response
            .headers_mut()
            .insert(name, HeaderValue::from_static(value));
    }
    if is_data {
        // Nothing personal stays in the browser's cache.
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

fn is_data(request: &Request) -> bool {
    request.uri().path().starts_with("/api/")
}

fn refusal(request: &Request) -> Option<Problem> {
    let forbidden = |message: &str| Some(Problem::new(Kind::Forbidden, message));
    let headers = request.headers();
    let host = match only(headers, &header::HOST) {
        Some(host) if is_loopback(host) => host,
        _ => return forbidden("JobHelm only answers on this computer. Open it at 127.0.0.1."),
    };
    if let Some(authority) = request.uri().authority()
        && !is_loopback(authority.as_str())
    {
        return forbidden("JobHelm only answers on this computer. Open it at 127.0.0.1.");
    }
    let site = HeaderName::from_static(SITE);
    if is_data(request)
        && headers.contains_key(&site)
        && !matches!(only(headers, &site), Some("same-origin" | "none"))
    {
        return forbidden("Another website tried to use JobHelm, so it was refused.");
    }
    if matches!(*request.method(), Method::GET | Method::HEAD) {
        return None;
    }
    if only(headers, &HeaderName::from_static(MARK)) != Some("1") {
        return forbidden("This change did not come from the JobHelm page, so it was refused.");
    }
    if headers.contains_key(header::ORIGIN) {
        let own = only(headers, &header::ORIGIN)
            .and_then(|origin| origin.strip_prefix("http://"))
            .is_some_and(|origin| origin.eq_ignore_ascii_case(host));
        if !own {
            return forbidden("Another website tried to change your data. JobHelm refused it.");
        }
    }
    None
}

/// The header's value, when it is there exactly once.
fn only<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

/// True for a name of this computer, with or without a port.
fn is_loopback(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        // The last colon of a bare IPv6 address does not start a port.
        Some((name, port)) if !host.ends_with(']') => {
            if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return false;
            }
            name
        }
        _ => host,
    };
    name.eq_ignore_ascii_case("localhost") || matches!(name, "127.0.0.1" | "[::1]")
}

#[cfg(test)]
mod tests {
    use super::is_loopback;

    #[test]
    fn only_names_of_this_computer_are_loopback() {
        for host in [
            "127.0.0.1",
            "127.0.0.1:4627",
            "localhost:4627",
            "LOCALHOST",
            "[::1]",
            "[::1]:4627",
        ] {
            assert!(is_loopback(host), "{host}");
        }
        for host in [
            "",
            ":4627",
            "evil.example",
            "evil.example:4627",
            "localhost.evil.example",
            "127.0.0.1.evil.example:4627",
            "localhost:4627@evil.example",
            "127.0.0.1:x",
            "127.0.0.1:",
            "0.0.0.0:4627",
            "192.168.1.5:4627",
            "::1",
        ] {
            assert!(!is_loopback(host), "{host}");
        }
    }
}
