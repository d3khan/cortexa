use crate::app_state::AppState;
use crate::auth::validate_token;
use crate::db::queries::{get_admin_stats, search_admin_users};
use crate::models::{AdminStatsResponse, AdminUserResponse, ErrorResponse};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct AdminStatsQuery {
    pub search: Option<String>,
}

pub async fn admin_stats(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<AdminStatsResponse>, (StatusCode, Json<ErrorResponse>)> {
    let token = extract_bearer_token(&headers).ok_or_else(|| {
        (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Missing authorization header")))
    })?;

    let claims = validate_token(&token, &state.jwt_secret)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid token"))))?;

    let _admin_email = std::env::var("ADMIN_USERNAME").unwrap_or_else(|_| "admin".to_string());
    if claims.sub != _admin_email {
        return Err((StatusCode::FORBIDDEN, Json(ErrorResponse::new("Admin access required"))));
    }

    match get_admin_stats(&state.pool).await {
        Ok(stats) => Ok(Json(stats)),
        Err(e) => {
            tracing::error!("Admin stats error: {}", e);
            Err((StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Failed to fetch stats"))))
        }
    }
}

pub async fn admin_users(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<AdminStatsQuery>,
) -> Result<Json<Vec<AdminUserResponse>>, (StatusCode, Json<ErrorResponse>)> {
    let token = extract_bearer_token(&headers).ok_or_else(|| {
        (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Missing authorization header")))
    })?;

    let claims = validate_token(&token, &state.jwt_secret)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid token"))))?;

    let _admin_email = std::env::var("ADMIN_USERNAME").unwrap_or_else(|_| "admin".to_string());
    if claims.sub != _admin_email {
        return Err((StatusCode::FORBIDDEN, Json(ErrorResponse::new("Admin access required"))));
    }

    let search = query.search.unwrap_or_default();
    match search_admin_users(&state.pool, &search).await {
        Ok(users) => Ok(Json(users)),
        Err(e) => {
            tracing::error!("Admin users error: {}", e);
            Err((StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Failed to fetch users"))))
        }
    }
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string())
}
