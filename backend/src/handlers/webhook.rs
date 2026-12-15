use crate::app_state::AppState;
use crate::auth::validate_token;
use crate::db::queries::update_user_premium;
use crate::models::ErrorResponse;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use std::sync::Arc;

pub async fn webhook(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> Result<StatusCode, (StatusCode, Json<ErrorResponse>)> {
    let signature = headers
        .get("x-paystack-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("Missing signature"))))?;

    let body = serde_json::to_string(&payload).unwrap_or_default();

    let webhook_secret = std::env::var("PAYSTACK_WEBHOOK_SECRET").unwrap_or_default();

    if !verify_paystack_signature(signature, &body, &webhook_secret) {
        return Err((StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid signature"))));
    }

    let event = payload.get("event").and_then(|v| v.as_str()).unwrap_or("");
    if event == "charge.success" {
        let data = payload.get("data").and_then(|v| v.as_object()).ok_or_else(|| {
            (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("Missing data")))
        })?;

        let metadata = data.get("metadata").and_then(|v| v.as_object()).ok_or_else(|| {
            (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("Missing metadata")))
        })?;

        let user_id_str = metadata.get("user_id").and_then(|v| v.as_str()).ok_or_else(|| {
            (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("Missing user_id")))
        })?;

        let user_id = uuid::Uuid::parse_str(user_id_str).map_err(|_| {
            (StatusCode::BAD_REQUEST, Json(ErrorResponse::new("Invalid user_id")))
        })?;

        update_user_premium(&state.pool, user_id, true).await.map_err(|_| {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Failed to update user")))
        })?;
    }

    Ok(StatusCode::OK)
}

fn verify_paystack_signature(signature: &str, body: &str, secret: &str) -> bool {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    type HmacSha256 = Hmac<Sha256>;
    let mut mac = match HmacSha256::new_from_slice(secret.as_bytes()) {
        Ok(m) => m,
        Err(_) => return false,
    };
    mac.update(body.as_bytes());
    mac.verify_slice(signature.as_bytes()).is_ok()
}
