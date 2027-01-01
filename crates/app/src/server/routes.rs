//! The API. Each route reads the request, and leaves the work to the rest of
//! the program.

use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, FromRequest, FromRequestParts, Multipart, Path, Query, Request, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use jiff::{Timestamp, ZonedDateTime};
use jobhelm_ai::{CvAdvice, SuggestedModel};
use jobhelm_core::{
    Application, ApplicationDraft, ApplicationUpdate, Decision, JobQuery, Overview, Page,
    StageChange, Suggestion,
};
use jobhelm_cv::CvReview;
use jobhelm_sources::CatalogEntry;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{
    App, Kind, Problem,
    assistant::{self, AiRequest, AiStatus, AiText, AiUpdate},
    boards::{self, BoardStatus, NewBoard, RefreshStatus},
    cv::{self, JobChoice, PastedCv, SavedCv},
    export,
    jobs::{self, ListedJob},
    mail::{self, MailStatus, NewMailAccount},
    state::to_the_end,
};

/// The most a request can hold: long notes and a pasted description fit easily.
const BODY_LIMIT: usize = 1024 * 1024;
/// The largest CV file, and a little for its wrapping.
const CV_LIMIT: usize = 10 * 1024 * 1024 + 4096;

type Answer<T> = Result<Json<T>, Problem>;
type Done = Result<StatusCode, Problem>;

pub(super) fn api(app: App) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/jobs", get(list_jobs))
        .route("/jobs/{id}", get(open_job))
        .route("/jobs/{id}/hidden", post(hide_job))
        .route("/boards", get(list_boards).post(add_board))
        .route("/boards/{key}", delete(remove_board))
        .route("/catalog", get(catalog))
        .route("/refresh", get(refresh_status).post(start_refresh))
        .route("/applications", get(applications).post(add_application))
        .route(
            "/applications/{id}",
            put(update_application).delete(delete_application),
        )
        .route("/applications/{id}/history", get(history))
        .route("/overview", get(overview))
        .route("/mail", get(mail_status))
        .route("/mail/accounts", post(add_mail_account))
        .route("/mail/accounts/{address}", delete(remove_mail_account))
        .route("/mail/sync", post(sync_mail))
        .route("/suggestions", get(suggestions))
        .route("/suggestions/{id}", post(decide))
        .route(
            "/cv",
            get(saved_cv)
                .put(save_cv)
                .layer(DefaultBodyLimit::max(CV_LIMIT)),
        )
        .route("/cv/review", post(review_cv))
        .route("/ai", get(ai_status).put(update_ai))
        .route("/ai/models", get(suggested_models))
        .route("/ai/improve-cv", post(improve_cv))
        .route("/ai/cover-letter", post(cover_letter))
        .route("/ai/answer", post(answer))
        .route("/export", get(export_applications))
        .fallback(async || Problem::new(Kind::NotFound, "There is nothing at this address."))
        .method_not_allowed_fallback(async || {
            Problem::new(Kind::WrongMethod, "This address does not do that.")
        })
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .with_state(app)
}

const UNCLEAR: &str = "JobHelm did not understand that request. Reload the page and try again.";

/// A JSON body. Its errors never quote the request, which may hold a password.
struct Body<T>(T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Body<T> {
    type Rejection = Problem;

    async fn from_request(request: Request, state: &S) -> Result<Self, Problem> {
        match Json::from_request(request, state).await {
            Ok(Json(body)) => Ok(Self(body)),
            Err(JsonRejection::BytesRejection(error))
                if error.status() == StatusCode::PAYLOAD_TOO_LARGE =>
            {
                Err(Problem::new(
                    Kind::TooLarge,
                    "That is too long for JobHelm. Shorten it and try again.",
                ))
            }
            Err(_) => Err(Problem::invalid(UNCLEAR)),
        }
    }
}

/// A part of the address, such as an id.
struct Part<T>(T);

impl<T: DeserializeOwned + Send, S: Send + Sync> FromRequestParts<S> for Part<T> {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Problem> {
        Path::from_request_parts(parts, state)
            .await
            .map(|Path(part)| Self(part))
            .map_err(|_| Problem::new(Kind::NotFound, "There is nothing at this address."))
    }
}

/// Tells a second copy of the program that this one is JobHelm.
async fn health() -> Json<Value> {
    Json(json!({ "app": "jobhelm", "version": env!("CARGO_PKG_VERSION") }))
}

// Jobs

async fn list_jobs(
    State(app): State<App>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Answer<Page<ListedJob>> {
    Ok(Json(jobs::list(&app, job_query(pairs)?).await?))
}

async fn open_job(State(app): State<App>, Part(id): Part<i64>) -> Answer<ListedJob> {
    Ok(Json(jobs::open(&app, id).await?))
}

/// Reads the filters. Lists can be repeated (`levels=mid&levels=senior`) or
/// joined with commas. A filter JobHelm does not know is an error: ignoring it
/// would show the wrong jobs.
fn job_query(pairs: Vec<(String, String)>) -> Result<JobQuery, Problem> {
    fn read<T: DeserializeOwned>(name: &str, value: Value) -> Result<T, Problem> {
        serde_json::from_value(value)
            .map_err(|_| Problem::invalid(format!("The filter \"{name}\" has an unknown value.")))
    }
    fn number(name: &str, value: &str) -> Result<u32, Problem> {
        value
            .parse()
            .map_err(|_| Problem::invalid(format!("The filter \"{name}\" must be a number.")))
    }
    fn list<T: DeserializeOwned>(name: &str, value: &str) -> Result<Vec<T>, Problem> {
        value
            .split(',')
            .map(|item| read(name, item.trim().into()))
            .collect()
    }
    fn flag(name: &str, value: &str) -> Result<bool, Problem> {
        match value {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            _ => Err(Problem::invalid(format!(
                "The filter \"{name}\" must be true or false."
            ))),
        }
    }
    let mut query = JobQuery::default();
    for (name, value) in pairs {
        if value.is_empty() {
            continue;
        }
        match name.as_str() {
            "text" => query.text = value,
            "levels" => query.levels.append(&mut list(&name, &value)?),
            "workplaces" => query.workplaces.append(&mut list(&name, &value)?),
            "posted_within_days" => query.posted_within_days = Some(number(&name, &value)?),
            "include_closed" => query.include_closed = flag(&name, &value)?,
            "include_hidden" => query.include_hidden = flag(&name, &value)?,
            "limit" => query.limit = number(&name, &value)?,
            "offset" => query.offset = number(&name, &value)?,
            _ => {
                return Err(Problem::invalid(format!(
                    "JobHelm has no filter called \"{name}\"."
                )));
            }
        }
    }
    Ok(query)
}

#[derive(Deserialize)]
struct Hidden {
    hidden: bool,
}

async fn hide_job(
    State(app): State<App>,
    Part(id): Part<i64>,
    Body(Hidden { hidden }): Body<Hidden>,
) -> Done {
    app.with_store(move |store| store.set_hidden(id, hidden))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// Boards

async fn list_boards(State(app): State<App>) -> Answer<Vec<BoardStatus>> {
    Ok(Json(boards::list(&app).await?))
}

async fn add_board(State(app): State<App>, Body(board): Body<NewBoard>) -> Answer<BoardStatus> {
    let added = to_the_end(async move { boards::add(&app, board).await });
    Ok(Json(added.await?))
}

async fn remove_board(State(app): State<App>, Part(key): Part<String>) -> Done {
    boards::remove(&app, key).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn catalog(State(app): State<App>) -> Json<&'static [CatalogEntry]> {
    Json(app.services().catalog())
}

async fn start_refresh(
    State(app): State<App>,
) -> Result<(StatusCode, Json<RefreshStatus>), Problem> {
    boards::start_refresh(&app).await?;
    Ok((StatusCode::ACCEPTED, Json(boards::refresh_status(&app))))
}

async fn refresh_status(State(app): State<App>) -> Json<RefreshStatus> {
    Json(boards::refresh_status(&app))
}

// Applications

async fn applications(State(app): State<App>) -> Answer<Vec<Application>> {
    Ok(Json(app.with_store(|store| store.applications()).await?))
}

async fn add_application(
    State(app): State<App>,
    Body(draft): Body<ApplicationDraft>,
) -> Result<(StatusCode, Json<Application>), Problem> {
    let added = app
        .with_store(move |store| store.add_application(&draft, Timestamp::now()))
        .await?;
    Ok((StatusCode::CREATED, Json(added)))
}

async fn update_application(
    State(app): State<App>,
    Part(id): Part<i64>,
    Body(update): Body<ApplicationUpdate>,
) -> Answer<Application> {
    let updated = app
        .with_store(move |store| store.update_application(id, &update, Timestamp::now()))
        .await?;
    Ok(Json(updated))
}

/// The version of an application that the user was looking at.
#[derive(Deserialize)]
struct Seen {
    updated_at: Timestamp,
}

async fn delete_application(
    State(app): State<App>,
    Part(id): Part<i64>,
    seen: Result<Query<Seen>, QueryRejection>,
) -> Done {
    let Query(Seen { updated_at }) = seen.map_err(|_| Problem::invalid(UNCLEAR))?;
    app.with_store(move |store| store.delete_application(id, updated_at))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn history(State(app): State<App>, Part(id): Part<i64>) -> Answer<Vec<StageChange>> {
    Ok(Json(app.with_store(move |store| store.history(id)).await?))
}

async fn overview(State(app): State<App>) -> Answer<Overview> {
    let today = ZonedDateTime::now().date();
    Ok(Json(
        app.with_store(move |store| store.overview(today)).await?,
    ))
}

async fn export_applications(State(app): State<App>) -> Result<Response, Problem> {
    let applications = app.with_store(|store| store.applications()).await?;
    let csv = export::csv(&applications)
        .map_err(|error| Problem::new(Kind::Internal, format!("The export failed ({error}).")))?;
    let name = format!(
        "attachment; filename=\"jobhelm-applications-{}.csv\"",
        ZonedDateTime::now().date()
    );
    // Excel needs this mark to read names with accents correctly.
    let mut content = b"\xef\xbb\xbf".to_vec();
    content.extend(csv);
    let headers = [
        (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
        (header::CONTENT_DISPOSITION, name),
    ];
    Ok((headers, content).into_response())
}

// Mail

async fn mail_status(State(app): State<App>) -> Answer<MailStatus> {
    Ok(Json(mail::status(&app).await?))
}

async fn add_mail_account(
    State(app): State<App>,
    Body(account): Body<NewMailAccount>,
) -> Answer<MailStatus> {
    let added = to_the_end(async move { mail::add_account(&app, account).await });
    Ok(Json(added.await?))
}

async fn remove_mail_account(State(app): State<App>, Part(address): Part<String>) -> Done {
    let removed = to_the_end(async move { mail::remove_account(&app, address).await });
    removed.await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn sync_mail(State(app): State<App>) -> Answer<MailStatus> {
    let status = async move {
        mail::sync(&app).await?;
        mail::status(&app).await
    };
    Ok(Json(to_the_end(status).await?))
}

async fn suggestions(State(app): State<App>) -> Answer<Vec<Suggestion>> {
    Ok(Json(app.with_store(|store| store.suggestions()).await?))
}

async fn decide(
    State(app): State<App>,
    Part(id): Part<i64>,
    Body(decision): Body<Decision>,
) -> Done {
    app.with_store(move |store| store.decide(id, decision, Timestamp::now()))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// CV and AI

async fn saved_cv(State(app): State<App>) -> Answer<Option<SavedCv>> {
    Ok(Json(cv::saved(&app).await?))
}

/// Takes a file from a form, or pasted text as JSON.
async fn save_cv(State(app): State<App>, request: Request) -> Answer<SavedCv> {
    let kind = request.headers().get(header::CONTENT_TYPE);
    if kind.is_some_and(|kind| kind.as_bytes().starts_with(b"application/json")) {
        let Body(pasted) = Body::<PastedCv>::from_request(request, &()).await?;
        return Ok(Json(cv::save_text(&app, pasted.text).await?));
    }
    let unreadable = |status: StatusCode| {
        if status == StatusCode::PAYLOAD_TOO_LARGE {
            Problem::new(
                Kind::TooLarge,
                "That file is too large. The limit is 10 MB.",
            )
        } else {
            Problem::invalid("The file did not arrive. Choose it again.")
        }
    };
    let mut form = Multipart::from_request(request, &())
        .await
        .map_err(|error| unreadable(error.status()))?;
    while let Some(field) = form
        .next_field()
        .await
        .map_err(|error| unreadable(error.status()))?
    {
        // The first part that is a file, whatever the form calls it.
        let Some(name) = field.file_name().map(str::to_owned) else {
            continue;
        };
        let bytes = field
            .bytes()
            .await
            .map_err(|error| unreadable(error.status()))?;
        return Ok(Json(cv::save(&app, &name, bytes.to_vec()).await?));
    }
    Err(Problem::invalid("Choose a file to add."))
}

async fn review_cv(State(app): State<App>, Body(choice): Body<JobChoice>) -> Answer<CvReview> {
    Ok(Json(cv::review(&app, choice).await?))
}

async fn ai_status(State(app): State<App>) -> Answer<AiStatus> {
    Ok(Json(assistant::status(&app).await?))
}

async fn update_ai(State(app): State<App>, Body(update): Body<AiUpdate>) -> Answer<AiStatus> {
    let updated = to_the_end(async move { assistant::update(&app, update).await });
    Ok(Json(updated.await?))
}

async fn suggested_models(State(app): State<App>) -> Json<&'static [SuggestedModel]> {
    Json(assistant::suggested_models(&app))
}

async fn improve_cv(State(app): State<App>, Body(request): Body<AiRequest>) -> Answer<CvAdvice> {
    Ok(Json(assistant::improve_cv(&app, request).await?))
}

async fn cover_letter(State(app): State<App>, Body(request): Body<AiRequest>) -> Answer<AiText> {
    Ok(Json(assistant::cover_letter(&app, request).await?))
}

async fn answer(State(app): State<App>, Body(request): Body<AiRequest>) -> Answer<AiText> {
    Ok(Json(assistant::answer(&app, request).await?))
}
