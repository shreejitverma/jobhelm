//! <https://jobicy.com/jobs-rss-feed>: pages by cursor through the last seven days.

use jobhelm_core::Workplace;
use serde::Deserialize;
use serde_json::Value;

use super::{Draft, MAX_PAGES, Source, day, id};
use crate::{BoardRead, SourceError, text};

const HOST: &str = "jobicy.com";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    jobs: Vec<Value>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_field_names, reason = "named as the service names them")]
struct Job {
    #[serde(deserialize_with = "id")]
    id: String,
    url: String,
    job_title: String,
    company_name: String,
    job_geo: Option<String>,
    pub_date: Option<String>,
    job_description: Option<String>,
}

pub(super) async fn read(source: &Source<'_>) -> Result<BoardRead, SourceError> {
    let mut found = source.collector();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut query = vec![("count", "100")];
        query.extend(cursor.as_deref().map(|cursor| ("cursor", cursor)));
        let page: Answer = match source.get(HOST, &["api", "jobs"], &query).await {
            Ok(page) => page,
            Err(error) => return found.stopped(error, HOST),
        };
        let next = page
            .next_cursor
            .filter(|next| !page.jobs.is_empty() && cursor.as_ref() != Some(next));
        found.add(page.jobs, |job: Job| {
            Some(Draft {
                external_id: job.id,
                company: job.company_name,
                title: job.job_title,
                url: job.url,
                location: job.job_geo.unwrap_or_default(),
                workplace: Some(Workplace::Remote),
                posted_on: day(job.pub_date.as_deref()),
                description: text::from_html(&job.job_description.unwrap_or_default()),
            })
        });
        if next.is_none() {
            break;
        }
        cursor = next;
    }
    found.finish(true, HOST)
}
