use crate::ai::embeddings::EmbeddingProvider;
use crate::app_state::AppState;
use crate::db::queries::{get_user_status, search_memories_recent};
use crate::handlers::{claims, error, ApiError};
use crate::models::{MemoriesResponse, UserStatusResponse};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct MemoriesQuery {
    pub prompt: String,
}

pub async fn user_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<UserStatusResponse>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    if claims.role != "user" {
        return Err(error(StatusCode::FORBIDDEN, "Registered account required"));
    }
    let user_id = claims
        .user_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Invalid user token"))?;

    let status = get_user_status(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("Failed to fetch user status: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Database error")
    })?;
    match status {
        Some(s) => Ok(Json(s)),
        None => Err(error(StatusCode::NOT_FOUND, "User not found")),
    }
}

pub async fn memories(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<MemoriesQuery>,
) -> Result<Json<MemoriesResponse>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    if claims.role != "user" {
        return Err(error(StatusCode::FORBIDDEN, "Registered account required"));
    }
    let user_id = claims
        .user_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Invalid user token"))?;

    let embedding = state.embedding_provider.embed(&query.prompt).await.map_err(|e| {
        tracing::warn!("Embedding failed: {}", e);
        error(StatusCode::BAD_GATEWAY, &format!("Embedding failed: {}", e))
    })?;
    let memories = search_memories_recent(&state.pool, user_id, &embedding, 5).await.map_err(|e| {
        tracing::error!("Memory search failed: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Database error")
    })?;
    Ok(Json(MemoriesResponse { memories }))
}
