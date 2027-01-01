//! <https://docs.recruitee.com/reference/intro-to-careers-site-api>: one answer holds the whole board.
//!
//! From 10 February 2027 this needs a token only the employer can create.

use jobhelm_core::Workplace;
use serde::Deserialize;
use serde_json::Value;

use super::{Draft, Source, day, id};
use crate::{BoardRead, SourceError, pay, text};

#[derive(Deserialize)]
struct Answer {
    offers: Vec<Value>,
}

#[derive(Deserialize)]
struct Offer {
    #[serde(deserialize_with = "id")]
    id: String,
    title: String,
    careers_url: String,
    company_name: Option<String>,
    location: Option<String>,
    remote: Option<bool>,
    hybrid: Option<bool>,
    on_site: Option<bool>,
    published_at: Option<String>,
    description: Option<String>,
    requirements: Option<String>,
    #[serde(default, deserialize_with = "pay::lenient")]
    salary: Option<Salary>,
}

#[derive(Deserialize)]
struct Salary {
    #[serde(default, deserialize_with = "pay::amount")]
    min: Option<f64>,
    #[serde(default, deserialize_with = "pay::amount")]
    max: Option<f64>,
    currency: Option<String>,
    period: Option<String>,
}

pub(super) async fn read(source: &Source<'_>, slug: &str) -> Result<BoardRead, SourceError> {
    let host = format!("{slug}.recruitee.com");
    let answer: Answer = source.get(&host, &["api", "offers", ""], &[]).await?;
    let mut found = source.collector();
    found.add(answer.offers, |offer: Offer| {
        let html = format!(
            "{}<p>{}",
            offer.description.unwrap_or_default(),
            offer.requirements.unwrap_or_default()
        );
        Some(Draft {
            pay: offer.salary.and_then(|salary| {
                pay::range(
                    salary.currency.as_deref(),
                    salary.min,
                    salary.max,
                    salary.period.as_deref(),
                )
            }),
            external_id: offer.id,
            company: source.company(offer.company_name.as_deref()),
            title: offer.title,
            url: offer.careers_url,
            location: offer.location.unwrap_or_default(),
            workplace: if offer.hybrid == Some(true) {
                Some(Workplace::Hybrid)
            } else if offer.remote == Some(true) {
                Some(Workplace::Remote)
            } else {
                (offer.on_site == Some(true)).then_some(Workplace::OnSite)
            },
            posted_on: day(offer.published_at.as_deref()),
            description: text::from_html(&html),
        })
    });
    found.finish(true, &host)
}
