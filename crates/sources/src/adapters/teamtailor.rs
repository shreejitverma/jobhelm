//! <https://support.teamtailor.com/en/articles/11171756-rss-feed-how-to-guide>:
//! an RSS feed per career site, in pages by `offset` and `per_page`.

use jiff::fmt::rfc2822;
use jobhelm_core::Workplace;
use serde::Deserialize;

use super::position::Position;
use super::{Draft, MAX_PAGES, Source, join, unreadable};
use crate::{BoardRead, SourceError, text};

#[derive(Deserialize)]
struct Rss {
    channel: Channel,
}

#[derive(Deserialize)]
struct Channel {
    title: Option<String>,
    #[serde(default, rename = "item")]
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    title: Option<String>,
    link: Option<String>,
    guid: Option<String>,
    description: Option<String>,
    pub_date: Option<String>,
    remote_status: Option<String>,
    locations: Option<Locations>,
}

#[derive(Deserialize)]
struct Locations {
    #[serde(default, rename = "location")]
    all: Vec<Location>,
}

#[derive(Deserialize)]
struct Location {
    name: Option<String>,
    city: Option<String>,
    country: Option<String>,
}

pub(super) async fn read(source: &Source<'_>, slug: &str) -> Result<BoardRead, SourceError> {
    let host = format!("{slug}.teamtailor.com");
    let mut found = source.collector();
    let mut position = Position::default();
    for _ in 0..MAX_PAGES {
        let query = [
            ("offset", &*position.offset().to_string()),
            ("per_page", "100"),
        ];
        let page = match source.bytes(&host, &["jobs.rss"], &query).await {
            Ok(body) => parse(&body).ok_or_else(|| unreadable(&host)),
            Err(error) => Err(error),
        };
        let mut page = match page {
            Ok(page) => page,
            Err(error) => return found.stopped(error, &host),
        };
        let more = position.take(&mut page.items, |item| item.guid.clone());
        let company = source.company(page.title.as_deref());
        for item in page.items {
            found.push(draft(company.clone(), item));
        }
        if more.is_none() {
            return found.finish(position.held(), &host);
        }
    }
    found.finish(false, &host)
}

fn parse(body: &[u8]) -> Option<Channel> {
    let text = std::str::from_utf8(body).ok()?;
    quick_xml::de::from_str::<Rss>(text)
        .ok()
        .map(|rss| rss.channel)
}

fn draft(company: String, item: Item) -> Draft {
    let places: Vec<String> = item
        .locations
        .map_or_default(|locations| locations.all)
        .iter()
        .map(|place| {
            let town = place
                .city
                .as_deref()
                .filter(|city| !city.trim().is_empty())
                .or(place.name.as_deref());
            join([town, place.country.as_deref()], ", ")
        })
        .collect();
    Draft {
        pay: None,
        external_id: item.guid.unwrap_or_default(),
        company,
        title: item.title.unwrap_or_default(),
        url: item.link.unwrap_or_default(),
        location: join(places.iter().map(|place| Some(place.as_str())), "; "),
        workplace: match item.remote_status.as_deref() {
            Some("fully") => Some(Workplace::Remote),
            Some("hybrid") => Some(Workplace::Hybrid),
            Some("onsite") => Some(Workplace::OnSite),
            // "none" means that the employer did not say.
            _ => None,
        },
        posted_on: item
            .pub_date
            .and_then(|date| Some(rfc2822::parse(&date).ok()?.date())),
        description: text::from_html(&item.description.unwrap_or_default()),
    }
}
