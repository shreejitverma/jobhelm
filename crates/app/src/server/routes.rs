//! The API. Each route reads the request, and leaves the work to the rest of
//! the program.

use axum::{
    Json, Router,
    body::Body as Backup,
    extract::{
        DefaultBodyLimit, FromRequest, FromRequestParts, Multipart, Path, Query, Request, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{MethodRouter, delete, get, post, put},
};
use jiff::{Timestamp, ZonedDateTime, civil::Date};
use jobhelm_ai::{CvAdvice, SuggestedModel};
use jobhelm_core::{
    Application, ApplicationDraft, ApplicationUpdate, BackupSummary, CvAnswer, CvInfo, Decision,
    ImportDone, ImportRecord, ImportUndone, JobQuery, Overview, Person, PersonDraft, StageChange,
    Suggestion,
};
use jobhelm_cv::{CvQuestionSet, CvReview};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use ts_rs::TS;

use crate::{
    App, Kind, Problem,
    assistant::{self, AiRequest, AiStatus, AiText, AiUpdate},
    boards::{self, BoardStatus, NewBoard, RefreshStatus, StarterBoard},
    cv::{self, Arrived, CvAnswerChange, CvName, CvWord, JobChoice, PastedCv, SavedCv},
    data::{self, RestoreDone},
    export,
    import::{self, ImportPreview, ImportRequest},
    jobs::{self, AddedJob, JobList, ListedJob, NewJob},
    mail::{self, MailStatus, NewMailAccount},
    state::{folder_code, to_the_end},
};

/// The most a request can hold: long notes and a pasted description fit easily.
const BODY_LIMIT: usize = 1024 * 1024;
/// The largest CV file, and a little for its wrapping.
const CV_LIMIT: usize = 10 * 1024 * 1024 + 4096;

/// The largest spreadsheet.
const IMPORT_LIMIT: usize = 8 * 1024 * 1024;

type Answer<T> = Result<Json<T>, Problem>;
type Done = Result<StatusCode, Problem>;

/// Every address under `/api`, and what answers there.
fn routes() -> Vec<(&'static str, MethodRouter<App>)> {
    vec![
        ("/health", get(health)),
        ("/jobs", get(list_jobs).post(add_job)),
        ("/jobs/{id}", get(open_job).delete(remove_job)),
        ("/jobs/{id}/hidden", post(hide_job)),
        ("/boards", get(list_boards).post(add_board)),
        ("/boards/{key}", delete(remove_board)),
        ("/catalog", get(catalog)),
        ("/employers", get(search_employers)),
        ("/refresh", get(refresh_status).post(start_refresh)),
        ("/applications", get(applications).post(add_application)),
        (
            "/applications/{id}",
            put(update_application).delete(delete_application),
        ),
        ("/applications/{id}/history", get(history)),
        (
            "/applications/{id}/people/{person}",
            put(link_person).delete(unlink_person),
        ),
        ("/applications/{id}/people/{person}/asked", put(set_asked)),
        (
            "/applications/{id}/people/{person}/followed-up",
            post(finish_follow_up),
        ),
        ("/people", get(list_people).post(add_person)),
        ("/people/{id}", put(update_person).delete(delete_person)),
        ("/overview", get(overview)),
        ("/mail", get(mail_status)),
        ("/mail/accounts", post(add_mail_account)),
        ("/mail/accounts/{address}", delete(remove_mail_account)),
        ("/mail/sync", post(sync_mail)),
        ("/suggestions", get(suggestions)),
        ("/suggestions/{id}", post(decide)),
        (
            "/cvs",
            get(list_cvs)
                .post(add_cv)
                .layer(DefaultBodyLimit::max(CV_LIMIT)),
        ),
        (
            "/cvs/{id}",
            get(get_cv)
                .put(replace_cv)
                .delete(delete_cv)
                .layer(DefaultBodyLimit::max(CV_LIMIT)),
        ),
        ("/cvs/{id}/name", put(rename_cv)),
        ("/cvs/{id}/main", post(set_main_cv)),
        ("/cvs/{id}/answers", get(cv_answers).put(set_cv_answer)),
        ("/cv/questions", get(cv_questions)),
        ("/cv/words", get(accepted_words).post(accept_word)),
        ("/cv/words/{word}", delete(forget_word)),
        ("/cv/review", post(review_cv)),
        ("/ai", get(ai_status).put(update_ai)),
        ("/ai/models", get(suggested_models)),
        ("/ai/improve-cv", post(improve_cv)),
        ("/ai/cover-letter", post(cover_letter)),
        ("/ai/answer", post(answer)),
        ("/export", get(export_applications)),
        (
            "/import/preview",
            post(preview_import).layer(DefaultBodyLimit::max(IMPORT_LIMIT)),
        ),
        (
            "/import",
            get(last_import)
                .post(run_import)
                .layer(DefaultBodyLimit::max(IMPORT_LIMIT)),
        ),
        ("/import/{id}", delete(undo_import)),
        ("/backup", get(backup)),
        // These count the size themselves while they write to disk.
        (
            "/restore/check",
            post(inspect_backup).layer(DefaultBodyLimit::disable()),
        ),
        ("/restore", post(restore).layer(DefaultBodyLimit::disable())),
        ("/licenses", get(licenses)),
        ("/quit", post(quit)),
    ]
}

/// Every address, as the router writes it. For checks that must leave none out.
#[must_use]
pub fn addresses() -> Vec<String> {
    let routes = routes().into_iter();
    routes.map(|(path, _)| format!("/api{path}")).collect()
}

pub(super) fn api(app: App) -> Router {
    routes()
        .into_iter()
        .fold(Router::new(), |router, (path, answer)| {
            router.route(path, answer)
        })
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
            Err(_) => Err(not_understood()),
        }
    }
}

fn not_understood() -> Problem {
    Problem::invalid(UNCLEAR)
}

/// The version the user was looking at, as `?based_on=` in the address of a
/// change that would otherwise replace or remove something newer.
struct Based(Timestamp);

impl<S: Send + Sync> FromRequestParts<S> for Based {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Problem> {
        #[derive(Deserialize)]
        struct Given {
            based_on: Timestamp,
        }
        let given = Query::<Given>::from_request_parts(parts, state).await;
        given
            .map(|Query(Given { based_on })| Self(based_on))
            .map_err(|_| not_understood())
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
/// The data folder is there as a short code, so that a second start can tell
/// whether this is the copy it would be.
async fn health(State(app): State<App>) -> Json<Value> {
    Json(json!({
        "app": "jobhelm",
        "version": env!("CARGO_PKG_VERSION"),
        "data": folder_code(app.folder()),
    }))
}

// Jobs

async fn list_jobs(
    State(app): State<App>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Answer<JobList> {
    let (query, place) = job_query(pairs)?;
    Ok(Json(jobs::list(&app, query, &place).await?))
}

async fn add_job(State(app): State<App>, Body(new): Body<NewJob>) -> Answer<AddedJob> {
    let added = to_the_end(async move { jobs::add(&app, new).await });
    Ok(Json(added.await?))
}

async fn remove_job(State(app): State<App>, Part(id): Part<i64>, Based(based_on): Based) -> Done {
    jobs::remove(&app, id, Some(based_on)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn open_job(State(app): State<App>, Part(id): Part<i64>) -> Answer<ListedJob> {
    let opened = to_the_end(async move { jobs::open(&app, id).await });
    Ok(Json(opened.await?))
}

/// Reads the filters. Lists are joined with commas. A filter JobHelm does not know is an error: ignoring it
/// would show the wrong jobs.
fn job_query(pairs: Vec<(String, String)>) -> Result<(JobQuery, String), Problem> {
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
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(Problem::invalid(format!(
                "The filter \"{name}\" must be true or false."
            ))),
        }
    }
    let (mut query, mut place) = (JobQuery::default(), String::new());
    for (name, value) in pairs {
        if value.is_empty() {
            continue;
        }
        match name.as_str() {
            "text" => query.text = value,
            "place" => place = value,
            "states_pay" => query.states_pay = flag(&name, &value)?,
            // Most titles state no level. `unstated` asks for those, too.
            "levels" => {
                let (unstated, stated): (Vec<&str>, Vec<&str>) = value
                    .split(',')
                    .map(str::trim)
                    .partition(|level| *level == "unstated");
                query.unstated_level = !unstated.is_empty();
                if !stated.is_empty() {
                    query.levels = list(&name, &stated.join(","))?;
                }
            }
            "workplaces" => query.workplaces = list(&name, &value)?,
            "posted_within_days" => query.posted_within_days = Some(number(&name, &value)?),
            "elsewhere" => query.elsewhere = flag(&name, &value)?,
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
    Ok((query, place))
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

async fn catalog(State(app): State<App>) -> Json<Vec<StarterBoard>> {
    Json(boards::starter_list(&app))
}

#[derive(Deserialize)]
struct Search {
    query: String,
}

async fn search_employers(Query(Search { query }): Query<Search>) -> Answer<Vec<StarterBoard>> {
    Ok(Json(boards::search(query).await?))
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

// People

#[derive(Deserialize)]
struct AtCompany {
    company: Option<String>,
}

async fn list_people(
    State(app): State<App>,
    Query(AtCompany { company }): Query<AtCompany>,
) -> Answer<Vec<Person>> {
    let people = app.with_store(move |store| match company {
        Some(company) => store.people_at(&company),
        None => store.people(),
    });
    Ok(Json(people.await?))
}

async fn add_person(
    State(app): State<App>,
    Body(draft): Body<PersonDraft>,
) -> Result<(StatusCode, Json<Person>), Problem> {
    let added = app.with_store(move |store| store.add_person(&draft, Timestamp::now()));
    Ok((StatusCode::CREATED, Json(added.await?)))
}

/// A person as they are to be, and the version this is based on.
#[derive(Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
struct PersonChange {
    #[serde(flatten)]
    draft: PersonDraft,
    /// The `updated_at` of the person that was shown.
    #[ts(type = "string")]
    based_on: Timestamp,
}

async fn update_person(
    State(app): State<App>,
    Part(id): Part<i64>,
    Body(change): Body<PersonChange>,
) -> Answer<Person> {
    let updated = app.with_store(move |store| {
        store.update_person(id, &change.draft, change.based_on, Timestamp::now())
    });
    Ok(Json(updated.await?))
}

async fn delete_person(
    State(app): State<App>,
    Part(id): Part<i64>,
    Based(based_on): Based,
) -> Done {
    app.with_store(move |store| store.delete_person(id, based_on))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// An application and a person, as in `/applications/3/people/7`.
type Pair = (i64, i64);

async fn link_person(
    State(app): State<App>,
    Part((application, person)): Part<Pair>,
) -> Answer<Person> {
    let linked =
        app.with_store(move |store| store.link_person(person, application, Timestamp::now()));
    Ok(Json(linked.await?))
}

async fn unlink_person(
    State(app): State<App>,
    Part((application, person)): Part<Pair>,
    Based(based_on): Based,
) -> Done {
    app.with_store(move |store| {
        store.unlink_person(person, application, based_on, Timestamp::now())
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// When the user asked for a referral, or `null` when they did not after all.
#[derive(Deserialize, TS)]
#[ts(export, export_to = "../../../web/src/api/generated/")]
struct Asked {
    // Leaving it out is an error: it must not erase a date.
    #[serde(deserialize_with = "Option::deserialize")]
    #[ts(type = "string | null")]
    asked_on: Option<Date>,
}

async fn set_asked(
    State(app): State<App>,
    Part((application, person)): Part<Pair>,
    Body(Asked { asked_on }): Body<Asked>,
) -> Answer<Person> {
    let asked = app
        .with_store(move |store| store.set_asked(person, application, asked_on, Timestamp::now()));
    Ok(Json(asked.await?))
}

async fn finish_follow_up(State(app): State<App>, Part((application, person)): Part<Pair>) -> Done {
    app.with_store(move |store| store.finish_follow_up(person, application))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// Importing, backups, and credits

async fn preview_import(
    State(app): State<App>,
    Body(request): Body<ImportRequest>,
) -> Answer<ImportPreview> {
    Ok(Json(import::preview(&app, request).await?))
}

async fn run_import(
    State(app): State<App>,
    Body(request): Body<ImportRequest>,
) -> Answer<ImportDone> {
    Ok(Json(import::run(&app, request).await?))
}

async fn last_import(State(app): State<App>) -> Answer<Option<ImportRecord>> {
    Ok(Json(app.with_store(|store| store.last_import()).await?))
}

async fn undo_import(State(app): State<App>, Part(id): Part<i64>) -> Answer<ImportUndone> {
    Ok(Json(
        app.with_store(move |store| store.undo_import(id)).await?,
    ))
}

async fn backup(State(app): State<App>) -> Result<Response, Problem> {
    let download = data::download(&app).await?;
    let headers = [
        (header::CONTENT_TYPE, "application/vnd.sqlite3".to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", download.name),
        ),
    ];
    Ok((headers, download.body).into_response())
}

async fn inspect_backup(State(app): State<App>, body: Backup) -> Answer<BackupSummary> {
    Ok(Json(data::inspect(&app, body.into_data_stream()).await?))
}

async fn restore(State(app): State<App>, body: Backup) -> Answer<RestoreDone> {
    let done = to_the_end(async move { data::restore(&app, body.into_data_stream()).await });
    Ok(Json(done.await?))
}

async fn licenses() -> String {
    crate::licenses()
}

/// Whether to stop even in the middle of something.
#[derive(Deserialize)]
struct Quit {
    #[serde(default)]
    anyway: bool,
}

async fn quit(State(app): State<App>, Body(Quit { anyway }): Body<Quit>) -> Done {
    app.quit(anyway)?;
    Ok(StatusCode::NO_CONTENT)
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

async fn list_cvs(State(app): State<App>) -> Answer<Vec<CvInfo>> {
    Ok(Json(cv::list(&app).await?))
}

async fn get_cv(State(app): State<App>, Part(id): Part<i64>) -> Answer<SavedCv> {
    Ok(Json(cv::get(&app, id).await?))
}

async fn add_cv(
    State(app): State<App>,
    request: Request,
) -> Result<(StatusCode, Json<SavedCv>), Problem> {
    let saved = cv::add(&app, arrived_cv(request).await?).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

async fn replace_cv(
    State(app): State<App>,
    Part(id): Part<i64>,
    Based(based_on): Based,
    request: Request,
) -> Answer<SavedCv> {
    let arrived = arrived_cv(request).await?;
    Ok(Json(cv::replace(&app, id, arrived, based_on).await?))
}

async fn rename_cv(
    State(app): State<App>,
    Part(id): Part<i64>,
    Body(CvName { name }): Body<CvName>,
) -> Answer<CvInfo> {
    let info = app.with_store(move |store| store.rename_cv(id, &name));
    Ok(Json(info.await?))
}

async fn set_main_cv(State(app): State<App>, Part(id): Part<i64>) -> Answer<CvInfo> {
    Ok(Json(
        app.with_store(move |store| store.set_main_cv(id)).await?,
    ))
}

async fn delete_cv(State(app): State<App>, Part(id): Part<i64>, Based(based_on): Based) -> Done {
    app.with_store(move |store| store.delete_cv(id, based_on))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn cv_answers(State(app): State<App>, Part(id): Part<i64>) -> Answer<Vec<CvAnswer>> {
    Ok(Json(
        app.with_store(move |store| store.cv_answers(id)).await?,
    ))
}

async fn set_cv_answer(
    State(app): State<App>,
    Part(id): Part<i64>,
    Body(change): Body<CvAnswerChange>,
) -> Answer<Option<CvAnswer>> {
    let CvAnswerChange {
        question,
        answer,
        based_on,
    } = change;
    let kept = app.with_store(move |store| {
        store.set_cv_answer(id, &question, &answer, based_on, Timestamp::now())
    });
    Ok(Json(kept.await?))
}

/// Questions that help people remember what they achieved.
async fn cv_questions() -> Json<&'static [CvQuestionSet]> {
    Json(jobhelm_cv::questions())
}

async fn accepted_words(State(app): State<App>) -> Answer<Vec<String>> {
    Ok(Json(cv::accepted_words(&app).await?))
}

async fn accept_word(State(app): State<App>, Body(CvWord { word }): Body<CvWord>) -> Done {
    cv::accept_word(&app, &word, true).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn forget_word(State(app): State<App>, Part(word): Part<String>) -> Done {
    cv::accept_word(&app, &word, false).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A file from a form, or pasted text as JSON.
async fn arrived_cv(request: Request) -> Result<Arrived, Problem> {
    let kind = request.headers().get(header::CONTENT_TYPE);
    if kind.is_some_and(|kind| kind.as_bytes().starts_with(b"application/json")) {
        let Body(PastedCv { text }) = Body::from_request(request, &()).await?;
        return Ok(Arrived::Text(text));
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
        return Ok(Arrived::File(name, bytes.to_vec()));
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
