use crate::app_state::AppState;
use crate::db::queries::migrate_guest_history;
use crate::handlers::{claims, error, ApiError};
use crate::models::{
    InitializePaymentResponse, MigrateGuestHistoryRequest, MigrateGuestHistoryResponse,
};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use std::sync::Arc;
use uuid::Uuid;

pub async fn initialize_payment(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<InitializePaymentResponse>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    if claims.role != "user" {
        return Err(error(StatusCode::FORBIDDEN, "Registered account required"));
    }
    let public_key = std::env::var("PAYSTACK_PUBLIC_KEY").unwrap_or_default();
    if public_key.contains("PLACEHOLDER") {
        return Err(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Payments are not configured yet",
        ));
    }
    let checkout_url = format!("https://checkout.paystack.com/{}", public_key);
    Ok(Json(InitializePaymentResponse { checkout_url }))
}

pub async fn migrate_guest_history_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<MigrateGuestHistoryRequest>,
) -> Result<Json<MigrateGuestHistoryResponse>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    if claims.role != "user" {
        return Err(error(StatusCode::FORBIDDEN, "Registered account required"));
    }
    let user_id = claims
        .user_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "Invalid user token"))?;

    let migrated = migrate_guest_history(&state.pool, user_id, payload.guest_id, &payload.messages)
        .await
        .map_err(|e| {
            tracing::error!("Guest history migration failed: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to migrate guest history",
            )
        })?;
    Ok(Json(MigrateGuestHistoryResponse { migrated }))
}
