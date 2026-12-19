pub mod admin;
pub mod admin_html;
pub mod auth;
pub mod chat;
pub mod conversations;
pub mod guest;
pub mod payment;
pub mod user;
pub mod web;
pub mod webhook;

use crate::app_state::AppState;
use crate::auth::validate_token;
use crate::models::{Claims, ErrorResponse};
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

pub type ApiError = (StatusCode, Json<ErrorResponse>);

pub fn error(status: StatusCode, message: &str) -> ApiError {
    (status, Json(ErrorResponse::new(message)))
}

pub fn bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string())
}

pub fn claims(state: &Arc<AppState>, headers: &HeaderMap) -> Result<(Claims, String), ApiError> {
    let token = bearer_token(headers)
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Missing authorization header"))?;
    let claims = validate_token(&token, &state.jwt_secret)
        .map_err(|_| error(StatusCode::UNAUTHORIZED, "Invalid or expired token"))?;
    Ok((claims, token))
}

pub fn ip_key(headers: &HeaderMap, addr: &ConnectInfo<SocketAddr>) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|| addr.0.ip().to_string())
}

pub fn allow_ip(
    state: &Arc<AppState>,
    key: &str,
    max: usize,
    window: Duration,
    scope: &str,
) -> Result<(), ApiError> {
    if state.rate.check(&format!("{}:{}", scope, key), max, window) {
        Ok(())
    } else {
        Err(error(StatusCode::TOO_MANY_REQUESTS, "Rate limit exceeded"))
    }
}
