//! The local server: the web app and its API, for this computer only.

mod assets;
mod guard;
mod routes;

pub use routes::addresses;

use std::io;

use axum::{
    Json, Router,
    http::StatusCode,
    middleware,
    response::{IntoResponse, Response},
};
use tokio::net::TcpListener;

pub use assets::{AssetSource, embedded};

use crate::{App, Kind, Problem};

/// Everything the server answers, behind the checks in `guard`.
pub fn router(app: App, assets: AssetSource) -> Router {
    Router::new()
        .nest("/api", routes::api(app))
        .fallback(move |method, uri| async move { assets::serve(&method, &uri, assets) })
        .layer(middleware::from_fn(guard::check))
}

/// Serves until the user quits. Requests that are running are finished.
pub async fn serve(listener: TcpListener, router: Router, app: App) -> io::Result<()> {
    axum::serve(listener, router)
        .with_graceful_shutdown(async move { app.until_quit().await })
        .await
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let status = match self.kind {
            Kind::Invalid => StatusCode::BAD_REQUEST,
            Kind::NotFound => StatusCode::NOT_FOUND,
            Kind::Conflict => StatusCode::CONFLICT,
            Kind::Forbidden => StatusCode::FORBIDDEN,
            Kind::NeedsText => StatusCode::UNPROCESSABLE_ENTITY,
            Kind::WrongMethod => StatusCode::METHOD_NOT_ALLOWED,
            Kind::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Kind::Outside => StatusCode::BAD_GATEWAY,
            Kind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = Json(serde_json::json!({ "error": self.message }));
        (status, body).into_response()
    }
}
