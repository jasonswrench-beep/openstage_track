use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, RawQuery, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use percent_encoding::percent_decode_str;
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::lrs::{self, parse_query, Lrs};
use crate::outside::{self, Gate};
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
    lrs: Arc<Lrs>,
}

/// The addresses for Track and the package, and those for a lesson on another
/// website, which may be served somewhere else.
pub fn routers(
    root: PathBuf,
    (address, token): (SocketAddr, &str),
    (outside_address, outside_token): (SocketAddr, &str),
    session: Arc<Session>,
    stage: Arc<Stage>,
    lrs: Arc<Lrs>,
) -> (Router, Router) {
    let app = App {
        root: Arc::new(root),
        course_base: format!("/{token}/course/").into(),
        session,
        stage,
        lrs,
    };
    let host: Arc<str> = address.to_string().into();
    let gate = Gate {
        host: outside_address.to_string().into(),
        lrs: Arc::clone(&app.lrs),
    };
    let for_outside = for_course(outside_token)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(gate, outside::guard))
        .with_state(app.clone());
    let for_track = Router::new()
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
        .route(
            &format!("/{token}/activity"),
            get(|| async { Html(include_str!("../assets/activity.html")) }),
        )
        .route(&format!("/{token}/activity.js"), get(activity_script))
        .route(&format!("/{token}/activity/start"), post(start_activity))
        .route(
            &format!("/{token}/activity/launches/{{launch}}/closing"),
            post(close_activity),
        )
        .route(
            &format!("/{token}/activity/launches/{{launch}}/heard"),
            get(activity_heard),
        )
        .merge(for_course(token))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(host, guard))
        .with_state(app);
    (for_track, for_outside)
}

/// The addresses that a cmi5 or xAPI course itself uses.
fn for_course(token: &str) -> Router<App> {
    Router::new()
        .route(
            &format!("/{token}/activity/closed"),
            get(|| async { Html(include_str!("../assets/closed.html")) }),
        )
        .route(
            &format!("/{token}/activity/fetch/{{key}}"),
            any(fetch_token),
        )
        .route(&format!("/{token}/xapi/{{*resource}}"), any(record_store))
}

/// The socket already refuses other computers. This also stops web pages in a
/// browser on this computer from reaching the server under another name (DNS
/// rebinding) or from another origin, and keeps responses out of caches. A lesson
/// on another website uses other addresses, which `outside.rs` guards.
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
    let is_origin = |value: &HeaderValue| value.as_bytes() == format!("http://{host}").as_bytes();
    is_for_host(headers, host) && headers.get(header::ORIGIN).is_none_or(is_origin)
}

pub fn is_for_host(headers: &HeaderMap, host: &str) -> bool {
    let is_host = |value: &HeaderValue| value.as_bytes() == host.as_bytes();
    headers.get(header::HOST).is_some_and(is_host)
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

async fn activity_script() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../assets/activity.js"),
    )
}

/// Takes the body for the same reason as [`start`].
async fn start_activity(
    State(app): State<App>,
    _body: Bytes,
) -> Result<Json<lrs::LaunchInfo>, StatusCode> {
    app.lrs.start().await.map(Json).ok_or(StatusCode::CONFLICT)
}

async fn close_activity(
    State(app): State<App>,
    UrlPath(launch): UrlPath<usize>,
    _body: Bytes,
) -> StatusCode {
    if let Some(launch) = app.lrs.close(launch) {
        tokio::spawn(async move { app.lrs.settle(launch).await });
    }
    StatusCode::NO_CONTENT
}

/// Tells the page around a lesson whether the lesson has sent anything.
async fn activity_heard(
    State(app): State<App>,
    UrlPath(launch): UrlPath<usize>,
) -> Result<Json<bool>, StatusCode> {
    app.lrs
        .is_heard(launch)
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn fetch_token(
    State(app): State<App>,
    UrlPath(key): UrlPath<String>,
    method: Method,
    headers: HeaderMap,
    _body: Bytes,
) -> Response {
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok());
    respond(app.lrs.fetch(&key, method.as_str(), origin))
}

async fn record_store(
    State(app): State<App>,
    UrlPath(resource): UrlPath<String>,
    RawQuery(query): RawQuery,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(query) = parse_query(query.as_deref().unwrap_or_default()) else {
        let message = "The address repeats a parameter or is not UTF-8.";
        return (StatusCode::BAD_REQUEST, message).into_response();
    };
    let headers = headers
        .iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_string(), value)
        })
        .collect();
    respond(app.lrs.handle(lrs::Request {
        method: method.as_str().into(),
        resource: resource.trim_end_matches('/').into(),
        query,
        headers,
        body: body.into(),
    }))
}

fn respond(answer: lrs::Response) -> Response {
    let mut response = Response::new(Body::from(answer.body));
    *response.status_mut() =
        StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    for (name, value) in answer.headers {
        // Fails only for a content type that could not have arrived as a header.
        if let Ok(value) = HeaderValue::from_str(&value) {
            response.headers_mut().insert(name, value);
        }
    }
    response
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
