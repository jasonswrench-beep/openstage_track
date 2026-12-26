use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use percent_encoding::percent_decode_str;
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::session::{LaunchInfo, Message, Session};
use crate::stage::{Answer, Order, Stage};

/// Far above anything a course should send in one go.
const MAX_BODY: usize = 16 * 1024 * 1024;

#[derive(Clone)]
struct App {
    root: Arc<PathBuf>,
    /// Where the package is served, for example "/<token>/course/".
    course_base: Arc<str>,
    session: Arc<Session>,
    stage: Arc<Stage>,
}

pub fn router(
    root: PathBuf,
    address: SocketAddr,
    token: &str,
    session: Arc<Session>,
    stage: Arc<Stage>,
) -> Router {
    let app = App {
        root: Arc::new(root),
        course_base: format!("/{token}/course/").into(),
        session,
        stage,
    };
    let host: Arc<str> = address.to_string().into();
    Router::new()
        .route(
            &format!("/{token}/player"),
            get(|| async { Html(include_str!("../assets/player.html")) }),
        )
        .route(&format!("/{token}/player.js"), get(player_script))
        .route(
            &format!("/{token}/stage"),
            get(|| async { Html(include_str!("../assets/stage.html")) }),
        )
        .route(&format!("/{token}/stage.js"), get(stage_script))
        .route(&format!("/{token}/stage/next"), post(stage_next))
        .route(&format!("/{token}/start"), post(start))
        .route(&format!("/{token}/launches/{{launch}}/calls"), post(calls))
        .route(&format!("/{token}/course/{{*path}}"), get(course_file))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(host, guard))
        .with_state(app)
}

/// The socket already refuses other computers. This also stops web pages in a
/// browser on this computer from reaching the server under another name (DNS
/// rebinding) or from another origin, and keeps responses out of caches.
async fn guard(State(host): State<Arc<str>>, request: Request, next: Next) -> Response {
    let allowed = is_own_request(request.headers(), &host);
    if !allowed {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn is_own_request(headers: &HeaderMap, host: &str) -> bool {
    let is_host = |value: &HeaderValue| value.as_bytes() == host.as_bytes();
    let is_origin = |value: &HeaderValue| value.as_bytes() == format!("http://{host}").as_bytes();
    headers.get(header::HOST).is_some_and(is_host)
        && headers.get(header::ORIGIN).is_none_or(is_origin)
}

async fn player_script() -> impl IntoResponse {
    script(include_str!("../assets/player.js"))
}

async fn stage_script() -> impl IntoResponse {
    script(include_str!("../assets/stage.js"))
}

fn script(source: &'static str) -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        source,
    )
}

/// Takes the stage's answer to its last order, if any, and gives it the next.
async fn stage_next(State(app): State<App>, Json(answer): Json<Option<Answer>>) -> Response {
    if let Some(answer) = answer {
        app.stage.answer(answer);
    }
    match app.stage.next().await {
        Some(order) => Json::<Order>(order).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

/// Takes the body, though it is empty JSON, because answering before it has
/// arrived would make the server drop the connection.
async fn start(State(app): State<App>, _body: Bytes) -> Result<Json<LaunchInfo>, StatusCode> {
    app.session
        .start(&app.course_base)
        .await
        .map(Json)
        .ok_or(StatusCode::CONFLICT)
}

async fn calls(
    State(app): State<App>,
    UrlPath(launch): UrlPath<usize>,
    Json(messages): Json<Vec<Message>>,
) -> StatusCode {
    match app.session.receive(launch, messages) {
        None => StatusCode::NOT_FOUND,
        Some(settling) => {
            if settling {
                tokio::spawn(async move { app.session.settle(launch).await });
            }
            StatusCode::NO_CONTENT
        }
    }
}

async fn course_file(State(app): State<App>, request: Request) -> Response {
    let file = request
        .uri()
        .path()
        .strip_prefix(&*app.course_base)
        .and_then(relative_path)
        .and_then(|path| find_file(&app.root, &path));
    let Some(file) = file else {
        return (StatusCode::NOT_FOUND, "This file is not in the package.").into_response();
    };
    // Handles content types and the range requests that video needs.
    match ServeFile::new(file).oneshot(request).await {
        Ok(response) => response.map(Body::new),
        Err(never) => match never {},
    }
}

/// Decodes a URL path into a path that cannot climb out of the package.
fn relative_path(path: &str) -> Option<PathBuf> {
    path.split('/')
        .map(|segment| {
            let name = percent_decode_str(segment).decode_utf8().ok()?;
            let safe = !name.is_empty()
                && name != "."
                && name != ".."
                && !name.contains(['/', '\\', ':', '\0']);
            safe.then(|| name.into_owned())
        })
        .collect()
}

/// Resolves links too, so a link in the package cannot expose other files.
fn find_file(root: &Path, path: &Path) -> Option<PathBuf> {
    let file = root.join(path).canonicalize().ok()?;
    (file.starts_with(root) && file.is_file()).then_some(file)
}

/// Checks that a launch address stays inside the package.
pub fn check_launch_path(launch: &str) -> Result<(), String> {
    let path = launch.split(['?', '#']).next().unwrap_or_default();
    match relative_path(path) {
        Some(_) => Ok(()),
        None => Err(format!(
            "the launch address \"{launch}\" is not a file inside the package"
        )),
    }
}
