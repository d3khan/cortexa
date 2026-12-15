use crate::app_state::AppState;
use crate::auth::{hash_password, create_token};
use crate::db::queries::{create_user, get_user_by_email};
use crate::models::{AuthResponse, ErrorResponse};
use axum::{
    extract::State,
    http::StatusCode,
    Json,
};
use std::sync::Arc;

#[derive(serde::Deserialize)]
pub struct RegisterPayload {
    email: String,
    password: String,
}

#[derive(serde::Deserialize)]
pub struct LoginPayload {
    email: String,
    password: String,
}

pub async fn register(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<RegisterPayload>,
) -> Result<Json<AuthResponse>, (StatusCode, Json<ErrorResponse>)> {
    let existing_result = get_user_by_email(&state.pool, &payload.email).await;
    let existing: Option<crate::models::User> = match existing_result {
        Ok(u) => u,
        Err(e) => {
            tracing::error!("Database error checking existing user: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse::new("Database error")),
            ));
        }
    };

    if existing.is_some() {
        return Err((
            StatusCode::CONFLICT,
            Json(ErrorResponse::new("Email already registered")),
        ));
    }

    let password_hash = match hash_password(&payload.password) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!("Password hashing failed: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse::new("Password hashing failed")),
            ));
        }
    };

    let user = match create_user(&state.pool, &payload.email, &password_hash).await {
        Ok(u) => u,
        Err(e) => {
            tracing::error!("Failed to create user: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse::new("Failed to create user")),
            ));
        }
    };

    let token = match create_token(user.id, &user.email, user.is_premium, &state.jwt_secret) {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Token creation failed: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse::new("Token creation failed")),
            ));
        }
    };

    Ok(Json(AuthResponse {
        token,
        user_id: user.id.to_string(),
        is_premium: user.is_premium,
    }))
}

pub async fn login(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<LoginPayload>,
) -> Result<Json<AuthResponse>, (StatusCode, Json<ErrorResponse>)> {
    let user_result = get_user_by_email(&state.pool, &payload.email).await;
    let user_opt: Option<crate::models::User> = match user_result {
        Ok(u) => u,
        Err(e) => {
            tracing::error!("Database error looking up user: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse::new("Database error")),
            ));
        }
    };

    let user = match user_opt {
        Some(u) => u,
        None => return Err((StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid credentials")))),
    };

    let valid_result = crate::auth::verify_password(&payload.password, &user.password_hash);
    let valid = match valid_result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("Password verification failed: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse::new("Password verification failed")),
            ));
        }
    };

    if !valid {
        return Err((StatusCode::UNAUTHORIZED, Json(ErrorResponse::new("Invalid credentials"))));
    }

    let token = match create_token(user.id, &user.email, user.is_premium, &state.jwt_secret) {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Token creation failed: {}", e);
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse::new("Token creation failed")),
            ));
        }
    };

    Ok(Json(AuthResponse {
        token,
        user_id: user.id.to_string(),
        is_premium: user.is_premium,
    }))
}
