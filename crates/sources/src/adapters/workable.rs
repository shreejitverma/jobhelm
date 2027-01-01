//! <https://help.workable.com/hc/en-us/articles/115012771647>: one answer holds the whole board.

use jobhelm_core::Workplace;
use serde::Deserialize;
use serde_json::Value;

use super::{Draft, Source, day, join};
use crate::{BoardRead, SourceError, text};

/// The documented address, which redirects to the host that answers.
const HOST: &str = "www.workable.com";

#[derive(Deserialize)]
struct Answer {
    name: Option<String>,
    jobs: Vec<Value>,
}

#[derive(Deserialize)]
struct Job {
    shortcode: String,
    title: String,
    url: String,
    telecommuting: Option<bool>,
    city: Option<String>,
    state: Option<String>,
    country: Option<String>,
    published_on: Option<String>,
    description: Option<String>,
}

pub(super) async fn read(source: &Source<'_>, slug: &str) -> Result<BoardRead, SourceError> {
    let answer: Answer = source
        .get(HOST, &["api", "accounts", slug], &[("details", "true")])
        .await?;
    let company = source.company(answer.name.as_deref());
    let mut found = source.collector();
    found.add(answer.jobs, |job: Job| {
        Some(Draft {
            pay: None,
            location: join(
                [
                    job.city.as_deref(),
                    job.state.as_deref(),
                    job.country.as_deref(),
                ],
                ", ",
            ),
            external_id: job.shortcode,
            company: company.clone(),
            title: job.title,
            url: job.url,
            // `false` covers both hybrid and on-site, so it says nothing.
            workplace: (job.telecommuting == Some(true)).then_some(Workplace::Remote),
            posted_on: day(job.published_on.as_deref()),
            description: text::from_html(&job.description.unwrap_or_default()),
        })
    });
    found.finish(true, HOST)
}
