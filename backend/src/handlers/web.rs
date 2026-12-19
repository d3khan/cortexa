use crate::app_state::AppState;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue};
use axum::response::{Html, IntoResponse, Response};
use std::sync::Arc;

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_CSS: &str = include_str!("../web/app.css");
const APP_JS: &str = include_str!("../web/app.js");

fn cache_headers(static_file: bool) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if static_file {
        headers.insert(
            "Cache-Control",
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
    } else {
        headers.insert(
            "Cache-Control",
            HeaderValue::from_static("no-cache, no-store, must-revalidate"),
        );
    }
    headers
}

pub async fn index(_state: State<Arc<AppState>>) -> impl IntoResponse {
    let mut headers = cache_headers(false);
    headers.insert(
        "Content-Type",
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    (headers, Html(INDEX_HTML))
}

pub async fn stylesheet(_state: State<Arc<AppState>>) -> impl IntoResponse {
    let mut headers = cache_headers(true);
    headers.insert(
        "Content-Type",
        HeaderValue::from_static("text/css; charset=utf-8"),
    );
    (headers, APP_CSS)
}

pub async fn javascript(_state: State<Arc<AppState>>) -> impl IntoResponse {
    let mut headers = cache_headers(true);
    headers.insert(
        "Content-Type",
        HeaderValue::from_static("application/javascript; charset=utf-8"),
    );
    (headers, APP_JS)
}

pub async fn favicon(_state: State<Arc<AppState>>) -> Response {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><rect fill="#C5A059" rx="20" width="100" height="100"/><text x="50" y="68" font-size="50" text-anchor="middle" fill="#1A1A1A">C</text></svg>"##;
    let mut headers = cache_headers(true);
    headers.insert("Content-Type", HeaderValue::from_static("image/svg+xml"));
    (headers, svg).into_response()
}
