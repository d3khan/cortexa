use crate::app_state::AppState;
use crate::auth::validate_token;
use crate::ai::embeddings::EmbeddingProvider;
use crate::db::queries::{get_user_status, search_memories};
use crate::models::{ErrorResponse, MemoriesResponse, UserStatusResponse};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct MemoriesQuery {
    pub prompt: String,
}

pub async fn user_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<UserStatusResponse>, (StatusCode, Json<ErrorResponse>)> {
    let token = extract_bearer_token(&headers).ok_or_else(|| {
        (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Missing authorization header")))
    })?;

    let claims = validate_token(&token, &state.jwt_secret)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid token"))))?;

    let user_id = uuid::Uuid::parse_str(&claims.user_id)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid user ID"))))?;

    let status = get_user_status(&state.pool, user_id)
        .await
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Database error"))))?;

    match status {
        Some(s) => Ok(Json(s)),
        None => Err((StatusCode::NOT_FOUND, Json(ErrorResponse::new("User not found")))),
    }
}

pub async fn memories(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<MemoriesQuery>,
) -> Result<Json<MemoriesResponse>, (StatusCode, Json<ErrorResponse>)> {
    let token = extract_bearer_token(&headers).ok_or_else(|| {
        (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Missing authorization header")))
    })?;

    let claims = validate_token(&token, &state.jwt_secret)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid token"))))?;

    let user_id = uuid::Uuid::parse_str(&claims.user_id)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid user ID"))))?;

    let _embedding = match state.embedding_provider.embed(&query.prompt).await {
        Ok(e) => e,
        Err(err) => {
            tracing::error!("Embedding failed: {}", err);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Embedding failed"))));
        }
    };

    let _memories = match search_memories(&state.pool, user_id, &[]).await {
        Ok(m) => m,
        Err(e) => {
            tracing::error!("Memory search error: {}", e);
            return Err((StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Database error"))));
        }
    };

    Ok(Json(MemoriesResponse { memories: vec![] }))
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string())
}
