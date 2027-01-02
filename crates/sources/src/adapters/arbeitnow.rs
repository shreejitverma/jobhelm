//! <https://www.arbeitnow.com/blog/job-board-api>: pages by number, newest first.
//!
//! Pages cannot overlap, so a job can be missed when the list moves during a
//! read. That closes nothing, because a feed is never complete, and the next
//! read finds it.

use jiff::Timestamp;
use jobhelm_core::Workplace;
use serde::Deserialize;
use serde_json::Value;

use super::{Draft, MAX_PAGES, Source, day_of};
use crate::{BoardRead, SourceError, text};

const HOST: &str = "www.arbeitnow.com";

#[derive(Deserialize)]
struct Answer {
    data: Vec<Value>,
    links: Links,
}

#[derive(Deserialize)]
struct Links {
    next: Option<String>,
}

#[derive(Deserialize)]
struct Job {
    slug: String,
    company_name: String,
    title: String,
    url: String,
    location: Option<String>,
    remote: Option<bool>,
    created_at: Option<i64>,
    description: Option<String>,
}

pub(super) async fn read(source: &Source<'_>) -> Result<BoardRead, SourceError> {
    let mut found = source.collector();
    for number in 1..=MAX_PAGES {
        let query = [("page", &*number.to_string())];
        let page: Answer = match source.get(HOST, &["api", "job-board-api"], &query).await {
            Ok(page) => page,
            Err(error) => return found.stopped(error, HOST),
        };
        let last = page.links.next.is_none();
        found.add(page.data, |job: Job| {
            Some(Draft {
                pay: None,
                external_id: job.slug,
                company: job.company_name,
                title: job.title,
                url: job.url,
                location: job.location.unwrap_or_default(),
                // `false` covers both hybrid and on-site, so it says nothing.
                workplace: (job.remote == Some(true)).then_some(Workplace::Remote),
                posted_on: job
                    .created_at
                    .and_then(|at| day_of(Timestamp::from_second(at))),
                description: text::from_html(&job.description.unwrap_or_default()),
            })
        });
        if last {
            return found.finish(true, HOST);
        }
    }
    found.finish(false, HOST)
}
