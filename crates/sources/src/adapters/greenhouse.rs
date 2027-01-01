//! <https://docs.greenhouse.io/job-board.html>: one answer holds the whole board.

use serde::Deserialize;
use serde_json::Value;

use super::{Draft, Source, day, id};
use crate::{BoardRead, SourceError, pay, text};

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
    #[serde(default, deserialize_with = "pay::lenient")]
    pay_input_ranges: Option<Vec<PayRange>>,
}

#[derive(Deserialize)]
struct PayRange {
    #[serde(default, deserialize_with = "pay::amount")]
    min_cents: Option<f64>,
    #[serde(default, deserialize_with = "pay::amount")]
    max_cents: Option<f64>,
    currency_type: Option<String>,
    /// What the employer calls it. Only this says whether it is for a year or an hour.
    title: Option<String>,
}

/// How many "cents" make one unit of a currency, or `None` when that is not known.
///
/// For currencies without cents Greenhouse gives whole units: real postings
/// offer JPY 17,178,000, KRW 126,493,415, and HUF 1,000,000 a month. Others of
/// that kind have not been seen, and pay a hundred times wrong is worse than none.
fn cents(currency: &str) -> Option<f64> {
    match currency {
        "JPY" | "KRW" | "HUF" => Some(1.0),
        "BHD" | "BIF" | "CLP" | "DJF" | "GNF" | "IQD" | "ISK" | "JOD" | "KMF" | "KWD" | "LYD"
        | "OMR" | "PYG" | "RWF" | "TND" | "UGX" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => None,
        _ => Some(100.0),
    }
}

fn published_pay(ranges: Vec<PayRange>) -> Option<String> {
    pay::labelled(ranges.into_iter().filter_map(|range| {
        let currency = range.currency_type?;
        let cents = cents(&currency)?;
        let units = |amount: Option<f64>| amount.map(|amount| amount / cents);
        Some((
            range.title,
            pay::range(
                Some(&currency),
                units(range.min_cents),
                units(range.max_cents),
                None,
            )?,
        ))
    }))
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
            &[("content", "true"), ("pay_transparency", "true")],
        )
        .await?;
    let mut found = source.collector();
    found.add(answer.jobs, |job: Job| {
        Some(Draft {
            pay: job.pay_input_ranges.and_then(published_pay),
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
