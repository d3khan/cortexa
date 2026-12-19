use crate::app_state::AppState;
use crate::db::queries::{log_usage_event, update_user_premium};
use crate::handlers::{error, ApiError};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use hmac::{Hmac, Mac};
use sha2::Sha512;
use std::sync::Arc;
use uuid::Uuid;

pub async fn webhook(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    let secret = std::env::var("PAYSTACK_SECRET_KEY").unwrap_or_default();
    if secret.contains("PLACEHOLDER") || secret.is_empty() {
        tracing::warn!("Paystack webhook received but PAYSTACK_SECRET_KEY is not configured");
        return Err(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Paystack is not configured",
        ));
    }

    let signature = headers
        .get("x-paystack-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Missing x-paystack-signature"))?;

    if !verify_paystack_signature(signature, &body, &secret) {
        tracing::warn!("Rejected Paystack webhook with invalid signature");
        return Err(error(StatusCode::UNAUTHORIZED, "Invalid signature"));
    }

    let payload: serde_json::Value = serde_json::from_slice(&body).map_err(|e| {
        tracing::warn!("Invalid Paystack webhook JSON: {}", e);
        error(StatusCode::BAD_REQUEST, "Invalid JSON")
    })?;
    let event = payload.get("event").and_then(|v| v.as_str()).unwrap_or("");
    if event != "charge.success" {
        return Ok(StatusCode::OK);
    }

    let data = payload
        .get("data")
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "Missing data"))?;
    let user_id = data
        .get("metadata")
        .and_then(|m| m.get("user_id"))
        .and_then(|v| v.as_str())
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| {
            error(
                StatusCode::BAD_REQUEST,
                "Missing or invalid metadata.user_id",
            )
        })?;
    let amount_kobo = data.get("amount").and_then(|v| v.as_i64()).unwrap_or(0);
    let days = match amount_kobo {
        80000 => 30,   // 800 NGN monthly
        600000 => 365, // 6000 NGN yearly
        _ => 30,
    };
    let expires = chrono::Utc::now() + chrono::Duration::days(days);
    update_user_premium(&state.pool, user_id, expires)
        .await
        .map_err(|e| {
            tracing::error!("Failed to update premium after verified charge: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update premium",
            )
        })?;
    log_usage_event(
        &state.pool,
        Some(user_id),
        None,
        "premium_activated",
        Some(serde_json::json!({"amount_kobo": amount_kobo, "days": days})),
    )
    .await
    .map_err(|e| {
        tracing::error!("Failed to log premium activation: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to log payment")
    })?;

    Ok(StatusCode::OK)
}

fn verify_paystack_signature(signature: &str, body: &[u8], secret: &str) -> bool {
    type HmacSha512 = Hmac<Sha512>;
    let Ok(mut mac) = HmacSha512::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    let expected = hex::encode(mac.finalize().into_bytes());
    expected.eq_ignore_ascii_case(signature)
}
