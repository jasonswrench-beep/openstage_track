//! Lessons on other websites: which addresses Track opens, and how their pages
//! may talk to the server.
//!
//! A page from another website may ask only for its token and the record store,
//! under a secret of their own. `http.rs` refuses it everything else.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use url::Url;

use crate::http::{check_launch_path, is_for_host};
use crate::lrs::Lrs;

/// Headers of the answers that a course may read.
const READABLE: &str =
    "ETag, Last-Modified, X-Experience-API-Version, X-Experience-API-Consistent-Through";
const METHODS: &str = "GET, HEAD, POST, PUT, DELETE";

/// The address of a lesson on another website, or `None` for one in the package.
/// An `Err` says why Track can't open it.
pub fn site_of(launch: &str) -> Result<Option<Url>, String> {
    match Url::parse(launch) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => Ok(Some(url)),
        Ok(url) => Err(format!(
            "its address begins with \"{}:\", and Track opens only web pages",
            url.scheme()
        )),
        Err(url::ParseError::RelativeUrlWithoutBase) => check_launch_path(launch).map(|()| None),
        Err(error) => Err(format!(
            "the launch address \"{launch}\" is not valid: {error}"
        )),
    }
}

#[derive(Clone)]
pub struct Gate {
    pub host: Arc<str>,
    pub lrs: Arc<Lrs>,
}

/// Lets in only the page of the lesson that is open, and tells the browser so.
pub async fn guard(State(gate): State<Gate>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let origin = headers.get(header::ORIGIN).cloned();
    let is_welcome = origin
        .as_ref()
        .is_none_or(|origin| origin.to_str().is_ok_and(|origin| gate.lrs.admits(origin)));
    if !is_for_host(headers, &gate.host) || !is_welcome {
        return StatusCode::FORBIDDEN.into_response();
    }
    let asked = headers.contains_key(header::ACCESS_CONTROL_REQUEST_METHOD);
    let mut response = if request.method() == Method::OPTIONS && asked {
        permission(headers)
    } else {
        next.run(request).await
    };
    let answer = response.headers_mut();
    answer.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    answer.insert(header::VARY, HeaderValue::from_static("Origin"));
    if let Some(origin) = origin {
        answer.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        answer.insert(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            HeaderValue::from_static(READABLE),
        );
    }
    response
}

/// Answers a browser that asks what the page may send.
fn permission(asked: &HeaderMap) -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    let answer = response.headers_mut();
    answer.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static(METHODS),
    );
    // A header that was refused here would leave no trace in the call log.
    if let Some(names) = asked.get(header::ACCESS_CONTROL_REQUEST_HEADERS) {
        answer.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, names.clone());
    }
    // Some browsers ask this before a public website may reach this computer.
    if asked.contains_key("access-control-request-private-network") {
        answer.insert(
            HeaderName::from_static("access-control-allow-private-network"),
            HeaderValue::from_static("true"),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::site_of;

    #[test]
    fn opens_web_pages_and_files_in_the_package_only() {
        for launch in ["https://example.com/a?b#c", "http://localhost:8000/"] {
            assert_eq!(site_of(launch).unwrap().unwrap().as_str(), launch);
        }
        assert_eq!(site_of("lesson%201/index.html?a=b"), Ok(None));
        for launch in [
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
            "data:text/html,hello",
            "app://lesson",
            "//example.com/",
            "/etc/passwd",
            "../index.html",
            "https://",
            "",
        ] {
            assert!(site_of(launch).is_err(), "{launch}");
        }
    }
}
