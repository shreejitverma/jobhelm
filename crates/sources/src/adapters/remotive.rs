//! <https://github.com/remotive-com/remote-jobs-api>: one answer, a sample of recent jobs.

use jobhelm_core::Workplace;
use serde::Deserialize;
use serde_json::Value;

use super::{Draft, Source, day, id};
use crate::{BoardRead, SourceError, text};

const HOST: &str = "remotive.com";

#[derive(Deserialize)]
struct Answer {
    jobs: Vec<Value>,
}

#[derive(Deserialize)]
struct Job {
    #[serde(deserialize_with = "id")]
    id: String,
    url: String,
    title: String,
    company_name: String,
    candidate_required_location: Option<String>,
    publication_date: Option<String>,
    description: Option<String>,
}

pub(super) async fn read(source: &Source<'_>) -> Result<BoardRead, SourceError> {
    let answer: Answer = source.get(HOST, &["api", "remote-jobs"], &[]).await?;
    let mut found = source.collector();
    found.add(answer.jobs, |job: Job| {
        Some(Draft {
            external_id: job.id,
            company: job.company_name,
            title: job.title,
            url: job.url,
            location: job.candidate_required_location.unwrap_or_default(),
            workplace: Some(Workplace::Remote),
            posted_on: day(job.publication_date.as_deref()),
            description: text::from_html(&job.description.unwrap_or_default()),
        })
    });
    found.finish(true, HOST)
}
