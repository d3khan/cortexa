use crate::app_state::AppState;
use crate::db::queries::{
    create_conversation, delete_conversation, get_conversation, get_conversation_messages,
    list_conversations, update_conversation,
};
use crate::handlers::{claims, error, ApiError};
use crate::models::{ChatMessage, ConversationDetail, ConversationSummary};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct CreateConversationPayload {
    pub title: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdateConversationPayload {
    pub title: Option<String>,
    pub is_pinned: Option<bool>,
}

fn user_id_from(claims: &crate::models::Claims) -> Result<Uuid, ApiError> {
    if claims.role != "user" {
        return Err(error(StatusCode::FORBIDDEN, "Registered account required"));
    }
    claims
        .user_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Invalid user token"))
}

pub async fn list(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Vec<ConversationSummary>>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;
    let conversations = list_conversations(&state.pool, user_id)
        .await
        .map_err(|e| {
            tracing::error!("Failed to list conversations: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load conversations",
            )
        })?;
    Ok(Json(conversations))
}

pub async fn detail(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<ConversationDetail>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;

    let summary = get_conversation(&state.pool, user_id, conversation_id)
        .await
        .map_err(|e| {
            tracing::error!("Failed to load conversation: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load conversation",
            )
        })?;
    let Some(summary) = summary else {
        return Err(error(StatusCode::NOT_FOUND, "Conversation not found"));
    };

    let messages = get_conversation_messages(&state.pool, user_id, conversation_id)
        .await
        .map_err(|e| {
            tracing::error!("Failed to load conversation messages: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load conversation",
            )
        })?;
    let messages = messages
        .and_then(|value| serde_json::from_value::<Vec<ChatMessage>>(value).ok())
        .unwrap_or_default();

    Ok(Json(ConversationDetail { summary, messages }))
}

pub async fn create(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<CreateConversationPayload>,
) -> Result<Json<ConversationSummary>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;
    let conversation = create_conversation(&state.pool, user_id, payload.title.as_deref())
        .await
        .map_err(|e| {
            tracing::error!("Failed to create conversation: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create conversation",
            )
        })?;
    Ok(Json(conversation))
}

pub async fn update(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(conversation_id): Path<Uuid>,
    Json(payload): Json<UpdateConversationPayload>,
) -> Result<Json<ConversationSummary>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;

    let title = payload
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    if title.is_none() && payload.is_pinned.is_none() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Provide a title or is_pinned to update",
        ));
    }
    if let Some(title) = title {
        if title.chars().count() > 120 {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "Title must be 120 characters or fewer",
            ));
        }
    }

    let summary = update_conversation(
        &state.pool,
        user_id,
        conversation_id,
        title,
        payload.is_pinned,
    )
    .await
    .map_err(|e| {
        tracing::error!("Failed to update conversation: {}", e);
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update conversation",
        )
    })?;
    summary
        .map(Json)
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "Conversation not found"))
}

pub async fn delete(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(conversation_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;
    let deleted = delete_conversation(&state.pool, user_id, conversation_id)
        .await
        .map_err(|e| {
            tracing::error!("Failed to delete conversation: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to delete conversation",
            )
        })?;
    if deleted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(error(StatusCode::NOT_FOUND, "Conversation not found"))
    }
}

pub async fn messages(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(conversation_id): Path<Uuid>,
) -> Result<Json<Vec<ChatMessage>>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;

    let summary = get_conversation(&state.pool, user_id, conversation_id)
        .await
        .map_err(|e| {
            tracing::error!("Failed to load conversation: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load conversation",
            )
        })?;
    if summary.is_none() {
        return Err(error(StatusCode::NOT_FOUND, "Conversation not found"));
    }

    let messages = get_conversation_messages(&state.pool, user_id, conversation_id)
        .await
        .map_err(|e| {
            tracing::error!("Failed to load conversation messages: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load conversation",
            )
        })?;
    let messages = messages
        .and_then(|value| serde_json::from_value::<Vec<ChatMessage>>(value).ok())
        .unwrap_or_default();

    Ok(Json(messages))
}
