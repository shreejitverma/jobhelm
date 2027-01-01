//! <https://developers.ashbyhq.com/docs/public-job-posting-api>: one answer holds the whole board.

use jobhelm_core::Workplace;
use serde::Deserialize;
use serde_json::Value;

use super::{Draft, Source, day, join};
use crate::{BoardRead, SourceError, pay, text};

const HOST: &str = "api.ashbyhq.com";

#[derive(Deserialize)]
struct Answer {
    jobs: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_field_names, reason = "named as the service names them")]
struct Job {
    id: String,
    title: String,
    job_url: String,
    #[serde(default = "listed")]
    is_listed: bool,
    is_remote: Option<bool>,
    workplace_type: Option<String>,
    location: Option<String>,
    #[serde(default)]
    secondary_locations: Vec<Location>,
    published_at: Option<String>,
    description_html: Option<String>,
    #[serde(default, deserialize_with = "pay::lenient")]
    compensation: Option<Compensation>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Compensation {
    #[serde(default)]
    summary_components: Vec<Component>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Component {
    compensation_type: Option<String>,
    /// Such as `1 YEAR`.
    interval: Option<String>,
    currency_code: Option<String>,
    #[serde(default, deserialize_with = "pay::amount")]
    min_value: Option<f64>,
    #[serde(default, deserialize_with = "pay::amount")]
    max_value: Option<f64>,
}

/// The salary alone: equity and bonuses are rarely given as amounts.
fn salary(compensation: &Compensation) -> Option<String> {
    let salaries = compensation
        .summary_components
        .iter()
        .filter(|part| part.compensation_type.as_deref() == Some("Salary"));
    pay::labelled(salaries.filter_map(|part| {
        let range = pay::range(
            part.currency_code.as_deref(),
            part.min_value,
            part.max_value,
            part.interval.as_deref(),
        )?;
        Some((None, range))
    }))
}

#[derive(Deserialize)]
struct Location {
    location: Option<String>,
}

fn listed() -> bool {
    true
}

pub(super) async fn read(source: &Source<'_>, slug: &str) -> Result<BoardRead, SourceError> {
    let answer: Answer = source
        .get(
            HOST,
            &["posting-api", "job-board", slug],
            &[("includeCompensation", "true")],
        )
        .await?;
    let mut found = source.collector();
    found.add(answer.jobs, |job: Job| {
        let places = job
            .secondary_locations
            .iter()
            .map(|place| place.location.as_deref());
        job.is_listed.then(|| Draft {
            pay: job.compensation.as_ref().and_then(salary),
            location: join(std::iter::once(job.location.as_deref()).chain(places), "; "),
            external_id: job.id,
            company: source.company(None),
            title: job.title,
            url: job.job_url,
            workplace: match job.workplace_type.as_deref() {
                Some("Remote") => Some(Workplace::Remote),
                Some("Hybrid") => Some(Workplace::Hybrid),
                Some("OnSite") => Some(Workplace::OnSite),
                _ => (job.is_remote == Some(true)).then_some(Workplace::Remote),
            },
            posted_on: day(job.published_at.as_deref()),
            description: text::from_html(&job.description_html.unwrap_or_default()),
        })
    });
    found.finish(true, HOST)
}
