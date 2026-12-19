use crate::ai::embeddings::EmbeddingProvider;
use crate::ai::provider::{AIImage, AIProvider};
use crate::app_state::AppState;
use crate::db::queries::{
    append_conversation_messages, check_and_increment_upload, count_user_messages,
    create_conversation, increment_guest_message, insert_memory, log_usage_event, refund_upload,
    save_guest_chat_history, search_memories_full, search_memories_recent, touch_user,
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
    if !state
        .rate
        .check(&format!("chat:{}", token), 10, Duration::from_secs(60))
    {
        return Err(error(StatusCode::TOO_MANY_REQUESTS, "Rate limit exceeded"));
    }

    let mut text = String::new();
    let mut conversation_id: Option<Uuid> = None;
    let mut image: Option<AIImage> = None;

    while let Some(field) = multipart.next_field().await.map_err(|_| {
        tracing::warn!("Invalid multipart chat request");
        error(StatusCode::BAD_REQUEST, "Failed to read multipart field")
    })? {
        match field.name().unwrap_or("") {
            "text" => {
                text = field
                    .text()
                    .await
                    .map_err(|_| error(StatusCode::BAD_REQUEST, "Failed to read text field"))?;
            }
            "conversation_id" => {
                let value = field.text().await.map_err(|_| {
                    error(StatusCode::BAD_REQUEST, "Failed to read conversation_id")
                })?;
                let value = value.trim();
                if !value.is_empty() {
                    let parsed = Uuid::parse_str(value).map_err(|_| {
                        error(
                            StatusCode::BAD_REQUEST,
                            "conversation_id must be a valid UUID",
                        )
                    })?;
                    conversation_id = Some(parsed);
                }
            }
            "image" => {
                let content_type = field
                    .content_type()
                    .map(|ct| ct.to_string())
                    .unwrap_or_else(|| "application/octet-stream".to_string());
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|_| error(StatusCode::BAD_REQUEST, "Failed to read image field"))?;
                if bytes.is_empty() {
                    return Err(error(
                        StatusCode::BAD_REQUEST,
                        "The attached image is empty",
                    ));
                }
                if bytes.len() > 5 * 1024 * 1024 {
                    return Err(error(
                        StatusCode::PAYLOAD_TOO_LARGE,
                        "Images must be 5MB or smaller",
                    ));
                }
                if image.is_some() {
                    return Err(error(
                        StatusCode::BAD_REQUEST,
                        "Only one image per message is supported",
                    ));
                }
                image = Some(AIImage {
                    bytes: bytes.to_vec(),
                    media_type: normalize_media_type(&content_type),
                });
            }
            _ => {}
        }
    }

    if text.trim().is_empty() && image.is_none() {
        return Err(error(StatusCode::BAD_REQUEST, "A message is required"));
    }

    if let Some(img) = &image {
        match img.media_type.as_str() {
            "image/jpeg" | "image/png" | "image/webp" => {}
            _ => {
                return Err(error(
                    StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "Only JPEG, PNG, and WebP images are supported",
                ))
            }
        }
    }

    if claims.role == "guest" {
        return handle_guest_chat(state, claims.guest_id, text, image).await;
    }

    handle_user_chat(state, claims, text, image, conversation_id).await
}

fn normalize_media_type(content_type: &str) -> String {
    let base = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    match base.as_str() {
        "image/jpeg" | "image/jpg" => "image/jpeg".to_string(),
        "image/png" => "image/png".to_string(),
        "image/webp" => "image/webp".to_string(),
        other => other.to_string(),
    }
}

async fn handle_guest_chat(
    state: Arc<AppState>,
    guest_id: Option<String>,
    text: String,
    image: Option<AIImage>,
) -> Result<Json<serde_json::Value>, ApiError> {
    if image.is_some() {
        return Err(error(StatusCode::FORBIDDEN, "Sign in to upload images"));
    }
    let guest_id = guest_id
        .and_then(|id| Uuid::parse_str(&id).ok())
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Invalid guest token"))?;

    let count = increment_guest_message(&state.pool, guest_id)
        .await
        .map_err(|e| {
            tracing::error!("Failed to increment guest message count: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update guest session",
            )
        })?;
    let Some(count) = count else {
        return Err(error(StatusCode::TOO_MANY_REQUESTS, "GUEST_LIMIT"));
    };

    let ai_response = state.ai_router.chat(&text, &[]).await.map_err(|e| {
        tracing::error!("Guest AI request failed: {}", e);
        error(
            StatusCode::BAD_GATEWAY,
            &format!("AI provider failed: {}", e),
        )
    })?;

    let messages = serde_json::json!([
        {"role": "user", "content": text},
        {"role": "assistant", "content": ai_response}
    ]);
    save_guest_chat_history(&state.pool, guest_id, &messages)
        .await
        .map_err(|e| {
            tracing::error!("Failed to save guest chat event: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to save guest chat",
            )
        })?;

    Ok(Json(
        serde_json::json!({"response": ai_response, "guest_count": count}),
    ))
}

async fn handle_user_chat(
    state: Arc<AppState>,
    claims: crate::models::Claims,
    text: String,
    image: Option<AIImage>,
    conversation_id: Option<Uuid>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let user_id = claims
        .user_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Invalid user token"))?;

    let conversation_id = match conversation_id {
        Some(id) => {
            let exists = crate::db::queries::get_conversation(&state.pool, user_id, id)
                .await
                .map_err(|e| {
                    tracing::error!("Failed to load conversation: {}", e);
                    error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Failed to load conversation",
                    )
                })?
                .is_some();
            if !exists {
                return Err(error(StatusCode::NOT_FOUND, "Conversation not found"));
            }
            id
        }
        None => create_conversation(&state.pool, user_id, None)
            .await
            .map(|c| c.id)
            .map_err(|e| {
                tracing::error!("Failed to create conversation: {}", e);
                error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to create conversation",
                )
            })?,
    };

    let prompt = build_memory_context(&state, user_id, &text).await;

    if let Some(img) = image {
        let reserved_on = chrono::Utc::now().date_naive();
        let upload = check_and_increment_upload(&state.pool, user_id)
            .await
            .map_err(|e| {
                tracing::error!("Failed to check upload limit: {}", e);
                error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to check upload limit",
                )
            })?;
        let Some((daily, total)) = upload else {
            let limit = if claims.is_premium { 15 } else { 3 };
            return Err(error(
                StatusCode::TOO_MANY_REQUESTS,
                &format!(
                    "Daily limit reached. Upgrade to Premium for {} uploads/day.",
                    limit
                ),
            ));
        };

        let key = format!(
            "uploads/{}/{}.{}",
            user_id,
            Uuid::new_v4(),
            image_extension(&img.media_type)
        );
        if let Err(e) = state.s3.upload(&key, &img.bytes, &img.media_type).await {
            tracing::error!("S3 upload failed: {}", e);
            if let Err(refund_err) = refund_upload(&state.pool, user_id, reserved_on).await {
                tracing::error!("Failed to refund upload quota: {}", refund_err);
            }
            return Err(error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Image upload failed",
            ));
        }

        let ai_prompt = if text.trim().is_empty() {
            "Describe the attached image.".to_string()
        } else {
            prompt
        };
        let ai_result = state
            .ai_router
            .chat(&ai_prompt, std::slice::from_ref(&img))
            .await;
        if let Err(e) = state.s3.delete(&key).await {
            tracing::warn!("Failed to delete processed image {}: {}", key, e);
        }
        let ai_response = match ai_result {
            Ok(response) => response,
            Err(e) => {
                tracing::error!("Vision AI request failed: {}", e);
                if let Err(refund_err) = refund_upload(&state.pool, user_id, reserved_on).await {
                    tracing::error!("Failed to refund upload quota: {}", refund_err);
                }
                return Err(error(
                    StatusCode::BAD_GATEWAY,
                    &format!("AI provider failed: {}", e),
                ));
            }
        };

        let title = finish_user_chat(
            &state,
            user_id,
            conversation_id,
            &text,
            &ai_response,
            Some(&img),
        )
        .await?;
        return Ok(Json(serde_json::json!({
            "response": ai_response,
            "conversation_id": conversation_id,
            "title": title,
            "daily_uploads": daily,
            "total_uploads": total
        })));
    }

    let ai_response = state.ai_router.chat(&prompt, &[]).await.map_err(|e| {
        tracing::error!("AI request failed: {}", e);
        error(
            StatusCode::BAD_GATEWAY,
            &format!("AI provider failed: {}", e),
        )
    })?;
    let title =
        finish_user_chat(&state, user_id, conversation_id, &text, &ai_response, None).await?;
    Ok(Json(serde_json::json!({
        "response": ai_response,
        "conversation_id": conversation_id,
        "title": title
    })))
}

fn image_extension(media_type: &str) -> &'static str {
    match media_type {
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    }
}

async fn finish_user_chat(
    state: &Arc<AppState>,
    user_id: Uuid,
    conversation_id: Uuid,
    text: &str,
    ai_response: &str,
    image: Option<&AIImage>,
) -> Result<String, ApiError> {
    let now = chrono::Utc::now();
    let mut user_message = serde_json::json!({
        "role": "user",
        "content": text,
        "created_at": now,
    });
    if let Some(img) = image {
        user_message["attachment_type"] = serde_json::Value::String(img.media_type.clone());
    }
    let assistant_message = serde_json::json!({
        "role": "assistant",
        "content": ai_response,
        "created_at": now,
    });
    let messages = serde_json::json!([user_message, assistant_message]);

    let title = append_conversation_messages(&state.pool, user_id, conversation_id, &messages)
        .await
        .map_err(|e| {
            tracing::error!("Failed to append conversation messages: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to save chat history",
            )
        })?;
    let Some(title) = title else {
        return Err(error(StatusCode::NOT_FOUND, "Conversation not found"));
    };

    touch_user(&state.pool, user_id, "chat")
        .await
        .map_err(|e| {
            tracing::error!("Failed to update user activity: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update user activity",
            )
        })?;

    if image.is_some() {
        log_usage_event(&state.pool, Some(user_id), None, "upload", None)
            .await
            .ok();
    }

    let message_count = count_user_messages(&state.pool, user_id).await.unwrap_or(0);
    if message_count > 0 && message_count % 7 == 0 {
        let state = state.clone();
        let text = text.to_string();
        let response = ai_response.to_string();
        tokio::spawn(async move {
            extract_and_store_memories(state, user_id, text, response).await;
        });
    }
    Ok(title)
}

async fn build_memory_context(state: &Arc<AppState>, user_id: Uuid, text: &str) -> String {
    if text.trim().is_empty() {
        return text.to_string();
    }
    let embedding = match state.embedding_provider.embed(text).await {
        Ok(e) => e,
        Err(e) => {
            tracing::warn!("Embedding unavailable, continuing without memory: {}", e);
            return text.to_string();
        }
    };

    let mut memories = search_memories_recent(&state.pool, user_id, &embedding, 5)
        .await
        .unwrap_or_default();
    let lower = text.to_lowercase();
    let references_history = [
        "remember",
        "earlier",
        "previous",
        "before",
        "last time",
        "my name",
        "favorite",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if memories.is_empty() || references_history {
        let full = search_memories_full(&state.pool, user_id, &embedding, 5)
            .await
            .unwrap_or_default();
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

async fn extract_and_store_memories(
    state: Arc<AppState>,
    user_id: Uuid,
    user_text: String,
    ai_text: String,
) {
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

    for fact in extraction
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(3)
    {
        let clean = fact.trim_start_matches([
            '-', '*', ' ', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '.',
        ]);
        if clean.len() < 4 {
            continue;
        }
        match state.embedding_provider.embed(clean).await {
            Ok(embedding) => {
                if let Err(e) = insert_memory(
                    &state.pool,
                    user_id,
                    clean,
                    Some("conversation"),
                    &embedding,
                )
                .await
                {
                    tracing::warn!("Failed to store memory for {}: {}", user_id, e);
                }
            }
            Err(e) => tracing::warn!("Failed to embed memory for {}: {}", user_id, e),
        }
    }
}
