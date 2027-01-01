//! <https://docs.greenhouse.io/job-board.html>: one answer holds the whole board.

use serde::Deserialize;
use serde_json::Value;

use super::{Draft, Source, day, id};
use crate::{BoardRead, SourceError, text};

const HOST: &str = "boards-api.greenhouse.io";

#[derive(Deserialize)]
struct Answer {
    jobs: Vec<Value>,
    meta: Option<Meta>,
}

#[derive(Deserialize)]
struct Meta {
    total: Option<usize>,
}

#[derive(Deserialize)]
struct Job {
    #[serde(deserialize_with = "id")]
    id: String,
    title: String,
    absolute_url: String,
    company_name: Option<String>,
    location: Option<Location>,
    first_published: Option<String>,
    content: Option<String>,
}

#[derive(Deserialize)]
struct Location {
    name: Option<String>,
}

pub(super) async fn read(source: &Source<'_>, slug: &str) -> Result<BoardRead, SourceError> {
    let answer: Answer = source
        .get(
            HOST,
            &["v1", "boards", slug, "jobs"],
            &[("content", "true")],
        )
        .await?;
    let mut found = source.collector();
    found.add(answer.jobs, |job: Job| {
        Some(Draft {
            external_id: job.id,
            company: source.company(job.company_name.as_deref()),
            title: job.title,
            url: job.absolute_url,
            location: job.location.and_then(|l| l.name).unwrap_or_default(),
            workplace: None,
            posted_on: day(job.first_published.as_deref()),
            // The HTML arrives escaped once more.
            description: text::from_html(&text::unescape(&job.content.unwrap_or_default())),
        })
    });
    let total = answer.meta.and_then(|meta| meta.total);
    let all = total.is_none_or(|total| found.count() >= total);
    found.finish(all, HOST)
}
