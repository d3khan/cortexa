use crate::app_state::AppState;
use crate::ai::provider::AIProvider;
use crate::auth::validate_token;
use crate::db::queries::{
    check_and_increment_upload, save_chat_history,
};
use crate::models::ErrorResponse;
use axum::{
    extract::{Multipart, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use std::sync::Arc;

pub async fn chat(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ErrorResponse>)> {
    let token = extract_bearer_token(&headers).ok_or_else(|| {
        (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Missing authorization header")))
    })?;

    let claims = validate_token(&token, &state.jwt_secret)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid token"))))?;

    let user_id = uuid::Uuid::parse_str(&claims.user_id)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid user ID"))))?;

    let mut text = String::new();
    let mut image_bytes: Option<Vec<u8>> = None;
    let mut content_type: Option<String> = None;

    while let Some(field) = multipart.next_field().await.map_err(|_| {
        (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("Failed to read multipart field")))
    })? {
        let name = field.name().unwrap_or("").to_string();
        if name == "text" {
            text = field.text().await.map_err(|_| {
                (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("Failed to read text field")))
            })?;
        } else if name == "image" {
            content_type = field.content_type().map(|ct| ct.to_string());
            image_bytes = Some(field.bytes().await.map_err(|_| {
                (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("Failed to read image field")))
            })?.to_vec());
        }
    }

    let has_image = image_bytes.is_some();

    if has_image {
        let allowed = check_and_increment_upload(&state.pool, user_id, claims.is_premium)
            .await
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Failed to check upload limit"))))?;

        if !allowed {
            let limit = if claims.is_premium { 15 } else { 3 };
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                Json(ErrorResponse::new(&format!("Daily limit reached. Upgrade to Premium for {} uploads/day.", limit))),
            ));
        }

        let key = format!("uploads/{}/{}.jpg", user_id, uuid::Uuid::new_v4());
        let ct = content_type.as_deref().unwrap_or("image/jpeg");

        let img_data = image_bytes.take().unwrap();

        match state.s3.upload(&key, &img_data, ct).await {
            Ok(_) => {
                let images = vec![img_data.clone()];
                let ai_result = state.ai_router.chat(&text, &images).await;

                let _ = state.s3.delete(&key).await;

                match ai_result {
                    Ok(ai_response) => {
                        let messages = serde_json::json!([
                            {"role": "user", "content": text},
                            {"role": "assistant", "content": ai_response}
                        ]);

                        save_chat_history(&state.pool, user_id, &messages).await.map_err(|_| {
                            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Failed to save chat history")))
                        })?;

                        Ok(Json(serde_json::json!({"response": ai_response})))
                    }
                    Err(e) => Err((
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(ErrorResponse::new(&format!("AI provider failed: {}", e))),
                    )),
                }
            }
            Err(e) => Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse::new(&format!("Image upload failed: {}", e))),
            )),
        }
    } else {
        let ai_response = state.ai_router.chat(&text, &[]).await.map_err(|e| {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new(&format!("AI provider failed: {}", e))))
        })?;

        let messages = serde_json::json!([
            {"role": "user", "content": text},
            {"role": "assistant", "content": ai_response}
        ]);

        save_chat_history(&state.pool, user_id, &messages).await.map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Failed to save chat history")))
        })?;

        Ok(Json(serde_json::json!({"response": ai_response})))
    }
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string())
}
