//! <https://github.com/lever/postings-api>: pages by `skip` and `limit`.

use jiff::Timestamp;
use jobhelm_core::Workplace;
use serde::Deserialize;
use serde_json::Value;

use super::{Draft, MAX_PAGES, Source, day_of, join};
use crate::{BoardRead, SourceError, pay, text};

/// An employer is in one region; its address does not say which.
const HOSTS: [&str; 2] = ["api.lever.co", "api.eu.lever.co"];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    id: String,
    text: String,
    hosted_url: String,
    created_at: Option<i64>,
    workplace_type: Option<String>,
    #[serde(default)]
    categories: Categories,
    description: Option<String>,
    #[serde(default)]
    lists: Vec<List>,
    additional: Option<String>,
    #[serde(default, deserialize_with = "pay::lenient")]
    salary_range: Option<SalaryRange>,
}

#[derive(Deserialize)]
struct SalaryRange {
    #[serde(default, deserialize_with = "pay::amount")]
    min: Option<f64>,
    #[serde(default, deserialize_with = "pay::amount")]
    max: Option<f64>,
    currency: Option<String>,
    /// Such as `per-year-salary`.
    interval: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Categories {
    location: Option<String>,
    all_locations: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct List {
    text: Option<String>,
    content: Option<String>,
}

pub(super) async fn read(source: &Source<'_>, slug: &str) -> Result<BoardRead, SourceError> {
    let [global, european] = HOSTS;
    match read_region(source, slug, global).await {
        Err(SourceError::NotFound { .. }) => read_region(source, slug, european).await,
        read => read,
    }
}

async fn read_region(
    source: &Source<'_>,
    slug: &str,
    host: &str,
) -> Result<BoardRead, SourceError> {
    let mut found = source.collector();
    let mut skip = 0;
    for _ in 0..MAX_PAGES {
        let query = [
            ("mode", "json"),
            ("skip", &skip.to_string()),
            ("limit", "100"),
        ];
        let page: Vec<Value> = match source.get(host, &["v0", "postings", slug], &query).await {
            Ok(page) => page,
            Err(error) => return found.stopped(error, host),
        };
        // Only an empty page proves the end: the service could lower its page
        // size, and then a short page would look like the last.
        if page.is_empty() {
            return found.finish(true, host);
        }
        skip += page.len();
        found.add(page, |job: Job| Some(draft(source, job)));
    }
    found.finish(false, host)
}

fn draft(source: &Source<'_>, job: Job) -> Draft {
    let mut html = job.description.unwrap_or_default();
    for list in job.lists {
        html.push_str("<h3>");
        html.push_str(&list.text.unwrap_or_default());
        html.push_str("</h3><ul>");
        html.push_str(&list.content.unwrap_or_default());
        html.push_str("</ul>");
    }
    html.push_str("<p>");
    html.push_str(&job.additional.unwrap_or_default());
    let places = job.categories.all_locations.unwrap_or_default();
    Draft {
        pay: job.salary_range.and_then(|salary| {
            pay::range(
                salary.currency.as_deref(),
                salary.min,
                salary.max,
                salary.interval.as_deref(),
            )
        }),
        external_id: job.id,
        company: source.company(None),
        title: job.text,
        url: job.hosted_url,
        location: join(
            std::iter::once(job.categories.location.as_deref())
                .chain(places.iter().map(|place| Some(place.as_str()))),
            "; ",
        ),
        workplace: match job.workplace_type.as_deref() {
            Some("remote") => Some(Workplace::Remote),
            Some("hybrid") => Some(Workplace::Hybrid),
            Some("on-site" | "onsite") => Some(Workplace::OnSite),
            _ => None,
        },
        posted_on: job
            .created_at
            .and_then(|at| day_of(Timestamp::from_millisecond(at))),
        description: text::from_html(&html),
    }
}
