use crate::app_state::AppState;
use crate::auth::validate_token;
use crate::db::queries::migrate_guest_history;
use crate::models::{ErrorResponse, InitializePaymentResponse, MigrateGuestHistoryRequest, MigrateGuestHistoryResponse};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use std::sync::Arc;

pub async fn initialize_payment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<InitializePaymentResponse>, (StatusCode, Json<ErrorResponse>)> {
    let token = extract_bearer_token(&headers).ok_or_else(|| {
        (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Missing authorization header")))
    })?;

    let _claims = validate_token(&token, &state.jwt_secret)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid token"))))?;

    let public_key = std::env::var("PAYSTACK_PUBLIC_KEY").unwrap_or_default();
    let checkout_url = format!("https://checkout.paystack.com/{}", public_key);

    Ok(Json(InitializePaymentResponse { checkout_url }))
}

pub async fn migrate_guest_history_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<MigrateGuestHistoryRequest>,
) -> Result<Json<MigrateGuestHistoryResponse>, (StatusCode, Json<ErrorResponse>)> {
    let token = extract_bearer_token(&headers).ok_or_else(|| {
        (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Missing authorization header")))
    })?;

    let claims = validate_token(&token, &state.jwt_secret)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid token"))))?;

    let user_id = uuid::Uuid::parse_str(&claims.user_id)
        .map_err(|_| (StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid user ID"))))?;

    let migrated_count = migrate_guest_history(&state.pool, user_id, &payload.messages)
        .await
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, Json(ErrorResponse::new("Failed to migrate guest history"))))?;

    Ok(Json(MigrateGuestHistoryResponse { migrated: migrated_count }))
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string())
}
