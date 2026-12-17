use crate::ai::embeddings::EmbeddingProvider;
use crate::ai::provider::AIProvider;
use crate::app_state::AppState;
use crate::db::queries::{
    check_and_increment_upload, count_user_messages, increment_guest_message, insert_memory,
    save_chat_history, save_guest_chat_history, search_memories_full, search_memories_recent,
    touch_user,
};
use crate::handlers::{claims, error, ApiError};
use axum::extract::{Multipart, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

pub async fn chat(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (claims, token) = claims(&state, &headers)?;
    if !state.rate.check(&format!("chat:{}", token), 10, Duration::from_secs(60)) {
        return Err(error(StatusCode::TOO_MANY_REQUESTS, "Rate limit exceeded"));
    }

    let mut text = String::new();
    let mut image_bytes: Option<Vec<u8>> = None;
    let mut content_type: Option<String> = None;

    while let Some(field) = multipart.next_field().await.map_err(|e| {
        tracing::warn!("Invalid multipart chat request: {}", e);
        error(StatusCode::BAD_REQUEST, "Failed to read multipart field")
    })? {
        match field.name().unwrap_or("") {
            "text" => {
                text = field.text().await.map_err(|_| error(StatusCode::BAD_REQUEST, "Failed to read text field"))?;
            }
            "image" => {
                content_type = field.content_type().map(|ct| ct.to_string());
                let bytes = field.bytes().await.map_err(|_| error(StatusCode::BAD_REQUEST, "Failed to read image field"))?;
                if bytes.len() > 5 * 1024 * 1024 {
                    return Err(error(StatusCode::PAYLOAD_TOO_LARGE, "Images must be 5MB or smaller"));
                }
                image_bytes = Some(bytes.to_vec());
            }
            _ => {}
        }
    }

    if text.trim().is_empty() && image_bytes.is_none() {
        return Err(error(StatusCode::BAD_REQUEST, "A message is required"));
    }

    if claims.role == "guest" {
        return handle_guest_chat(state, claims.guest_id, text, image_bytes).await;
    }

    handle_user_chat(state, claims, text, image_bytes, content_type).await
}

async fn handle_guest_chat(
    state: Arc<AppState>,
    guest_id: Option<String>,
    text: String,
    image_bytes: Option<Vec<u8>>,
) -> Result<Json<serde_json::Value>, ApiError> {
    if image_bytes.is_some() {
        return Err(error(StatusCode::FORBIDDEN, "Sign in to upload images"));
    }
    let guest_id = guest_id
        .and_then(|id| Uuid::parse_str(&id).ok())
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Invalid guest token"))?;

    let count = increment_guest_message(&state.pool, guest_id).await.map_err(|e| {
        tracing::error!("Failed to increment guest message count: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update guest session")
    })?;
    let Some(count) = count else {
        return Err(error(StatusCode::TOO_MANY_REQUESTS, "GUEST_LIMIT"));
    };

    let ai_response = state.ai_router.chat(&text, &[]).await.map_err(|e| {
        tracing::error!("Guest AI request failed: {}", e);
        error(StatusCode::BAD_GATEWAY, &format!("AI provider failed: {}", e))
    })?;

    let messages = serde_json::json!([
        {"role": "user", "content": text},
        {"role": "assistant", "content": ai_response}
    ]);
    save_guest_chat_history(&state.pool, guest_id, &messages).await.map_err(|e| {
        tracing::error!("Failed to save guest chat event: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to save guest chat")
    })?;

    Ok(Json(serde_json::json!({"response": ai_response, "guest_count": count})))
}

async fn handle_user_chat(
    state: Arc<AppState>,
    claims: crate::models::Claims,
    text: String,
    image_bytes: Option<Vec<u8>>,
    content_type: Option<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let user_id = claims
        .user_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Invalid user token"))?;

    let prompt = build_memory_context(&state, user_id, &text).await;

    if let Some(img_data) = image_bytes {
        let upload = check_and_increment_upload(&state.pool, user_id).await.map_err(|e| {
            tracing::error!("Failed to check upload limit: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to check upload limit")
        })?;
        let Some((daily, total)) = upload else {
            let limit = if claims.is_premium { 15 } else { 3 };
            return Err(error(
                StatusCode::TOO_MANY_REQUESTS,
                &format!("Daily limit reached. Upgrade to Premium for {} uploads/day.", limit),
            ));
        };

        let key = format!("uploads/{}/{}.jpg", user_id, Uuid::new_v4());
        let content_type = content_type.as_deref().unwrap_or("image/jpeg");
        state.s3.upload(&key, &img_data, content_type).await.map_err(|e| {
            tracing::error!("S3 upload failed: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, &format!("Image upload failed: {}", e))
        })?;

        let ai_result = state.ai_router.chat(&prompt, &[img_data]).await;
        if let Err(e) = state.s3.delete(&key).await {
            tracing::warn!("Failed to delete processed image {}: {}", key, e);
        }
        let ai_response = ai_result.map_err(|e| {
            tracing::error!("Vision AI request failed: {}", e);
            error(StatusCode::BAD_GATEWAY, &format!("AI provider failed: {}", e))
        })?;

        finish_user_chat(&state, user_id, &text, &ai_response).await?;
        return Ok(Json(serde_json::json!({
            "response": ai_response,
            "daily_uploads": daily,
            "total_uploads": total
        })));
    }

    let ai_response = state.ai_router.chat(&prompt, &[]).await.map_err(|e| {
        tracing::error!("AI request failed: {}", e);
        error(StatusCode::BAD_GATEWAY, &format!("AI provider failed: {}", e))
    })?;
    finish_user_chat(&state, user_id, &text, &ai_response).await?;
    Ok(Json(serde_json::json!({"response": ai_response})))
}

async fn finish_user_chat(state: &Arc<AppState>, user_id: Uuid, text: &str, ai_response: &str) -> Result<(), ApiError> {
    let messages = serde_json::json!([
        {"role": "user", "content": text},
        {"role": "assistant", "content": ai_response}
    ]);
    save_chat_history(&state.pool, user_id, &messages).await.map_err(|e| {
        tracing::error!("Failed to save chat history: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to save chat history")
    })?;
    touch_user(&state.pool, user_id, "chat").await.map_err(|e| {
        tracing::error!("Failed to update user activity: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update user activity")
    })?;

    let message_count = count_user_messages(&state.pool, user_id).await.unwrap_or(0);
    if message_count > 0 && message_count % 7 == 0 {
        let state = state.clone();
        let text = text.to_string();
        let response = ai_response.to_string();
        tokio::spawn(async move {
            extract_and_store_memories(state, user_id, text, response).await;
        });
    }
    Ok(())
}

async fn build_memory_context(state: &Arc<AppState>, user_id: Uuid, text: &str) -> String {
    let embedding = match state.embedding_provider.embed(text).await {
        Ok(e) => e,
        Err(e) => {
            tracing::warn!("Embedding unavailable, continuing without memory: {}", e);
            return text.to_string();
        }
    };

    let mut memories = search_memories_recent(&state.pool, user_id, &embedding, 5).await.unwrap_or_default();
    let lower = text.to_lowercase();
    let references_history = ["remember", "earlier", "previous", "before", "last time", "my name", "favorite"]
        .iter()
        .any(|needle| lower.contains(needle));
    if memories.is_empty() || references_history {
        let full = search_memories_full(&state.pool, user_id, &embedding, 5).await.unwrap_or_default();
        memories.extend(full);
    }

    let mut seen = HashSet::new();
    let facts: Vec<String> = memories
        .into_iter()
        .filter(|m| seen.insert(m.fact.clone()))
        .map(|m| m.fact)
        .collect();
    if facts.is_empty() {
        return text.to_string();
    }
    format!(
        "Relevant long-term memories for this user (use only when relevant):\n- {}\n\nCurrent user message:\n{}",
        facts.join("\n- "),
        text
    )
}

async fn extract_and_store_memories(state: Arc<AppState>, user_id: Uuid, user_text: String, ai_text: String) {
    let prompt = format!(
        "Extract 1 to 3 durable facts about the user from this exchange. Return only one fact per line, no numbering, no commentary.\nUser: {}\nAssistant: {}",
        user_text, ai_text
    );
    let extraction = match state.ai_router.chat(&prompt, &[]).await {
        Ok(text) => text,
        Err(e) => {
            tracing::warn!("Memory extraction failed for {}: {}", user_id, e);
            return;
        }
    };

    for fact in extraction.lines().map(str::trim).filter(|line| !line.is_empty()).take(3) {
        let clean = fact.trim_start_matches(['-', '*', ' ', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '.']);
        if clean.len() < 4 {
            continue;
        }
        match state.embedding_provider.embed(clean).await {
            Ok(embedding) => {
                if let Err(e) = insert_memory(&state.pool, user_id, clean, Some("conversation"), &embedding).await {
                    tracing::warn!("Failed to store memory for {}: {}", user_id, e);
                }
            }
            Err(e) => tracing::warn!("Failed to embed memory for {}: {}", user_id, e),
        }
    }
}
