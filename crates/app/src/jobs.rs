//! Jobs, with what to say about where they come from.

use jobhelm_core::{Job, JobQuery, Page, StoreError};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{App, Problem};

/// A stored job and the credit its source asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
pub struct ListedJob {
    /// The job.
    #[serde(flatten)]
    pub job: Job,
    /// The service it was read from, such as `Remotive`.
    pub service: String,
    /// True when it comes from a feed of other sites' jobs. Show the service's
    /// name next to a link to the posting: the feeds ask for that.
    pub from_feed: bool,
    /// Why the description could not be fetched. Only when one job is opened.
    pub description_error: Option<String>,
}

/// Jobs that fit the query, newest first.
pub async fn list(app: &App, query: JobQuery) -> Result<Page<ListedJob>, Problem> {
    let page = app.with_store(move |store| store.jobs(&query)).await?;
    Ok(Page {
        items: page
            .items
            .into_iter()
            .map(|job| listed(app, job, None))
            .collect(),
        total: page.total,
    })
}

/// One job with its description, which some boards only give one at a time. It
/// is fetched once and then kept. If that fails, the rest of the job is still
/// there, with the reason.
pub async fn open(app: &App, id: i64) -> Result<ListedJob, Problem> {
    let job = app
        .with_store(move |store| store.job(id)?.ok_or(StoreError::NotFound("job")))
        .await?;
    if !job.posting.description.is_empty() {
        return Ok(listed(app, job, None));
    }
    let posting = &job.posting;
    let fetched = app
        .services()
        .description(&posting.source, &posting.external_id)
        .await;
    Ok(match fetched {
        Ok(Some(text)) if !text.trim().is_empty() => {
            let job = app
                .with_store(move |store| store.set_description(id, text.trim()))
                .await?;
            listed(app, job, None)
        }
        Ok(_) => listed(app, job, None),
        Err(error) => listed(app, job, Some(error.0)),
    })
}

fn listed(app: &App, job: Job, description_error: Option<String>) -> ListedJob {
    let source = &job.posting.source;
    let rules = app.services().board_rules(source);
    ListedJob {
        service: rules.map_or_else(|| source.clone(), |rules| rules.service.to_owned()),
        from_feed: rules.is_some_and(|rules| rules.is_feed),
        job,
        description_error,
    }
}
