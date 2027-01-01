//! <https://developers.smartrecruiters.com/docs/posting-api>: pages by `offset`.
//!
//! The list has no descriptions; each needs its own request, which would be
//! thousands for a large employer. They are fetched one at a time when wanted.
//! The service answers with an empty list for a name it does not know. An empty
//! board is therefore checked against `/departments`, which can say for certain
//! that there is no such employer, and is otherwise reported as a problem.

use jobhelm_core::Workplace;
use serde::Deserialize;
use serde_json::Value;

use super::position::Position;
use super::{Draft, MAX_PAGES, Source, day, join, raw_id};
use crate::{BoardRead, CountryCode, SourceError, text};

const HOST: &str = "api.smartrecruiters.com";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    total_found: usize,
    content: Vec<Value>,
}

/// Only that it exists matters.
#[derive(Deserialize)]
struct Departments {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    id: String,
    name: String,
    company: Company,
    location: Option<Location>,
    released_date: Option<String>,
    visibility: Option<String>,
}

#[derive(Deserialize)]
struct Company {
    identifier: String,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_field_names, reason = "named as the service names them")]
struct Location {
    city: Option<String>,
    region: Option<String>,
    country: Option<String>,
    full_location: Option<String>,
    remote: Option<bool>,
    hybrid: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Details {
    /// False once the employer has closed the job, which keeps its page.
    active: Option<bool>,
    job_ad: JobAd,
}

#[derive(Deserialize)]
struct JobAd {
    sections: Sections,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sections {
    company_description: Option<Section>,
    job_description: Option<Section>,
    qualifications: Option<Section>,
    additional_information: Option<Section>,
}

#[derive(Deserialize)]
struct Section {
    title: Option<String>,
    text: Option<String>,
}

pub(super) async fn read(source: &Source<'_>, slug: &str) -> Result<BoardRead, SourceError> {
    let mut found = source.collector();
    let mut position = Position::default();
    for _ in 0..MAX_PAGES {
        let query = [("limit", "100"), ("offset", &position.offset().to_string())];
        let mut page: Answer = match source
            .get(HOST, &["v1", "companies", slug, "postings"], &query)
            .await
        {
            Ok(page) => page,
            Err(error) => return found.stopped(error, HOST),
        };
        if page.total_found == 0 && found.count() == 0 {
            let path = ["v1", "companies", slug, "departments"];
            return match source.get::<Departments>(HOST, &path, &[]).await {
                Err(gone @ SourceError::NotFound { .. }) => Err(gone),
                // An employer that moved away keeps its departments, so even a
                // known name does not prove that its jobs have closed.
                _ => Ok(found.nothing_listed(HOST)),
            };
        }
        let behind = position.take(&mut page.content, raw_id);
        found.add(page.content, |job: Job| {
            let listed = job
                .visibility
                .as_deref()
                .is_none_or(|visibility| visibility == "PUBLIC");
            listed.then(|| draft(source, job))
        });
        if behind.is_none_or(|behind| behind >= page.total_found) {
            let all = position.held() && found.count() >= page.total_found;
            return found.finish(all, HOST);
        }
    }
    found.finish(false, HOST)
}

fn draft(source: &Source<'_>, job: Job) -> Draft {
    let place = job.location.as_ref();
    let full = place
        .and_then(|place| place.full_location.clone())
        .filter(|full| !full.trim().is_empty());
    Draft {
        pay: None,
        url: format!(
            "https://jobs.smartrecruiters.com/{}/{}",
            job.company.identifier, job.id
        ),
        external_id: job.id,
        company: source.company(job.company.name.as_deref()),
        title: job.name,
        location: full.unwrap_or_else(|| {
            join(
                place.map_or([None; 3], |place| {
                    let country = place.country.as_deref().and_then(CountryCode::new);
                    let country = country.map(CountryCode::name);
                    [place.city.as_deref(), place.region.as_deref(), country]
                }),
                ", ",
            )
        }),
        workplace: match place.map(|place| (place.remote, place.hybrid)) {
            Some((_, Some(true))) => Some(Workplace::Hybrid),
            Some((Some(true), _)) => Some(Workplace::Remote),
            _ => None,
        },
        posted_on: day(job.released_date.as_deref()),
        description: String::new(),
    }
}

pub(super) async fn description(
    source: &Source<'_>,
    slug: &str,
    id: &str,
) -> Result<String, SourceError> {
    let details: Details = source
        .get(HOST, &["v1", "companies", slug, "postings", id], &[])
        .await?;
    if details.active == Some(false) {
        return Err(SourceError::JobClosed);
    }
    let Sections {
        company_description,
        job_description,
        qualifications,
        additional_information,
    } = details.job_ad.sections;
    let mut html = String::new();
    for section in [
        job_description,
        qualifications,
        additional_information,
        company_description,
    ]
    .into_iter()
    .flatten()
    {
        let Some(body) = section.text.filter(|body| !body.trim().is_empty()) else {
            continue;
        };
        html.push_str("<h3>");
        html.push_str(&section.title.unwrap_or_default());
        html.push_str("</h3><p>");
        html.push_str(&body);
    }
    Ok(text::from_html(&html))
}
