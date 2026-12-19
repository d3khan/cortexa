use crate::app_state::AppState;
use crate::auth::create_guest_token;
use crate::db::queries::{log_usage_event, upsert_guest_session};
use crate::handlers::{allow_ip, error, ip_key, ApiError};
use crate::models::{GuestSessionRequest, GuestSessionResponse};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

pub async fn guest_session(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<GuestSessionRequest>,
) -> Result<Json<GuestSessionResponse>, ApiError> {
    let key = ip_key(&headers, &ConnectInfo(addr));
    allow_ip(&state, &key, 3, Duration::from_secs(3600), "guest_session")?;

    let device_id = payload.device_id.trim();
    if device_id.is_empty() || device_id.len() > 200 {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "device_id is required and must be under 200 characters",
        ));
    }

    let guest_id = upsert_guest_session(&state.pool, device_id)
        .await
        .map_err(|e| {
            tracing::error!("Failed to create guest session: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create guest session",
            )
        })?;

    log_usage_event(&state.pool, None, Some(guest_id), "guest_session", None)
        .await
        .map_err(|e| {
            tracing::error!("Failed to log guest session: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to log guest session",
            )
        })?;

    let token = create_guest_token(guest_id, device_id, &state.jwt_secret).map_err(|e| {
        tracing::error!("Guest token creation failed: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Token creation failed")
    })?;

    Ok(Json(GuestSessionResponse {
        token,
        guest_id: guest_id.to_string(),
    }))
}
