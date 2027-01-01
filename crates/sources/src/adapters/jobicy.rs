//! <https://jobicy.com/jobs-rss-feed>: pages by cursor through the last seven days.
//!
//! The documentation says that those days are fixed when a read starts, but not
//! what the cursor does when a job goes. A job missed that way closes nothing,
//! because a feed is never complete, and the next read finds it.

use jobhelm_core::Workplace;
use serde::Deserialize;
use serde_json::Value;

use super::{Draft, MAX_PAGES, Source, day, id};
use crate::{BoardRead, SourceError, pay, text};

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
    #[serde(default, deserialize_with = "pay::amount")]
    salary_min: Option<f64>,
    #[serde(default, deserialize_with = "pay::amount")]
    salary_max: Option<f64>,
    #[serde(default, deserialize_with = "pay::lenient")]
    salary_currency: Option<String>,
    #[serde(default, deserialize_with = "pay::lenient")]
    salary_period: Option<String>,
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
        found.add(page.jobs, |job: Job| {
            Some(Draft {
                pay: pay::range(
                    job.salary_currency.as_deref(),
                    job.salary_min,
                    job.salary_max,
                    job.salary_period.as_deref(),
                ),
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
        match page.next_cursor {
            None => return found.finish(true, HOST),
            // The same cursor again would give the same page for ever.
            next if next == cursor => return found.finish(false, HOST),
            next => cursor = next,
        }
    }
    found.finish(false, HOST)
}
