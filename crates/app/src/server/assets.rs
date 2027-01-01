//! The web app, as built into `web/dist`.

use std::borrow::Cow;

use axum::{
    http::{Method, StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
};
use rust_embed::RustEmbed;

use crate::{Kind, Problem};

/// Finds a file of the web app by its path, without the leading slash.
pub type AssetSource = fn(&str) -> Option<Cow<'static, [u8]>>;

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
#[allow_missing = true]
struct WebApp;

/// The web app inside this program.
#[must_use]
pub fn embedded(path: &str) -> Option<Cow<'static, [u8]>> {
    WebApp::get(path).map(|file| file.data)
}

const NOT_BUILT: &str = "<!doctype html>
<html lang=\"en\">
<meta charset=\"utf-8\">
<title>JobHelm</title>
<h1>The web app is not in this build</h1>
<p>JobHelm is running, but it was built without its pages.</p>
<p>To add them, run <code>npm install</code> and <code>npm run build</code> in the
<code>web</code> folder, then build JobHelm again.</p>
</html>
";

/// A file of the web app, or its page for any address that is not a file: the
/// page decides what to show there.
pub(super) fn serve(method: &Method, uri: &Uri, assets: AssetSource) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") {
        return Problem::new(Kind::NotFound, "There is nothing at this address.").into_response();
    }
    if !matches!(*method, Method::GET | Method::HEAD) {
        return Problem::new(Kind::WrongMethod, "This address is only for reading.")
            .into_response();
    }
    if !path.is_empty()
        && let Some(content) = assets(path)
    {
        // The build puts a fingerprint in these names, so they never change.
        let cache = if path.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        let kind = mime_guess::from_path(path).first_or_octet_stream();
        let headers = [
            (header::CONTENT_TYPE, kind.as_ref()),
            (header::CACHE_CONTROL, cache),
        ];
        return (headers, content).into_response();
    }
    let is_file = path
        .rsplit('/')
        .next()
        .is_some_and(|name| name.contains('.'));
    if is_file && path != "index.html" {
        return (StatusCode::NOT_FOUND, "There is no such file.").into_response();
    }
    let no_cache = [(header::CACHE_CONTROL, "no-cache")];
    match assets("index.html") {
        Some(page) => {
            let html = [(header::CONTENT_TYPE, "text/html; charset=utf-8")];
            (no_cache, html, page).into_response()
        }
        None => (StatusCode::SERVICE_UNAVAILABLE, no_cache, Html(NOT_BUILT)).into_response(),
    }
}
