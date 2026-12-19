use crate::app_state::AppState;
use crate::auth::{create_user_token, hash_password, verify_password};
use crate::db::queries::{get_user_by_email, register_user, touch_user};
use crate::handlers::{allow_ip, error, ip_key, ApiError};
use crate::models::{AuthResponse, ChatMessage, ConversationInput};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct RegisterPayload {
    email: String,
    username: String,
    password: String,
    confirm_password: Option<String>,
    guest_id: Option<Uuid>,
    conversations: Option<Vec<ConversationInput>>,
    messages: Option<Vec<ChatMessage>>,
}

#[derive(Deserialize)]
pub struct LoginPayload {
    email: String,
    password: String,
}

pub async fn register(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<RegisterPayload>,
) -> Result<Json<AuthResponse>, ApiError> {
    let key = ip_key(&headers, &ConnectInfo(addr));
    allow_ip(&state, &key, 5, Duration::from_secs(60), "auth")?;

    let email = payload.email.trim();
    let username = payload.username.trim();
    if email.is_empty() || !email.contains('@') {
        return Err(error(StatusCode::BAD_REQUEST, "A valid email is required"));
    }
    if username.len() < 2 || username.len() > 40 {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Username must be between 2 and 40 characters",
        ));
    }
    if payload.password.len() < 8 {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Password must be at least 8 characters",
        ));
    }
    if let Some(confirm) = &payload.confirm_password {
        if *confirm != payload.password {
            return Err(error(StatusCode::BAD_REQUEST, "Passwords do not match"));
        }
    } else {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "confirm_password is required",
        ));
    }

    let existing = get_user_by_email(&state.pool, email).await.map_err(|e| {
        tracing::error!("Database error checking existing user: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Database error")
    })?;
    if existing.is_some() {
        return Err(error(
            StatusCode::CONFLICT,
            "Email or username is already registered",
        ));
    }
    let existing_username = get_user_by_email(&state.pool, username)
        .await
        .map_err(|e| {
            tracing::error!("Database error checking username: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "Database error")
        })?;
    if existing_username.is_some() {
        return Err(error(
            StatusCode::CONFLICT,
            "Email or username is already registered",
        ));
    }

    let password_hash = hash_password(&payload.password).map_err(|e| {
        tracing::error!("Password hashing failed: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Password hashing failed")
    })?;

    let mut conversations: Vec<ConversationInput> = payload.conversations.unwrap_or_default();
    conversations.retain(|c| !c.messages.is_empty());
    if conversations.is_empty() {
        if let Some(messages) = payload.messages {
            if !messages.is_empty() {
                conversations.push(ConversationInput {
                    title: String::new(),
                    is_pinned: false,
                    created_at: None,
                    updated_at: None,
                    messages,
                });
            }
        }
    }

    let total_messages: usize = conversations.iter().map(|c| c.messages.len()).sum();
    if total_messages > 100 {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Guest history is too large to migrate",
        ));
    }

    let guest = payload.guest_id.map(|guest_id| (guest_id, conversations));

    let user = register_user(&state.pool, email, username, &password_hash, guest)
        .await
        .map_err(|e| {
            tracing::error!("Failed to register user: {}", e);
            if e.to_string().contains("duplicate") || e.to_string().contains("unique") {
                error(
                    StatusCode::CONFLICT,
                    "Email or username is already registered",
                )
            } else {
                error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to create user")
            }
        })?;

    let token = create_user_token(
        user.id,
        &user.email,
        &user.username,
        user.is_premium,
        &state.jwt_secret,
    )
    .map_err(|e| {
        tracing::error!("Token creation failed: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Token creation failed")
    })?;

    Ok(Json(AuthResponse {
        token,
        user_id: user.id.to_string(),
        email: user.email,
        username: user.username,
        is_premium: user.is_premium,
    }))
}

pub async fn login(
    State(state): State<Arc<AppState>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(payload): Json<LoginPayload>,
) -> Result<Json<AuthResponse>, ApiError> {
    let key = ip_key(&headers, &ConnectInfo(addr));
    allow_ip(&state, &key, 5, Duration::from_secs(60), "auth")?;

    let identifier = payload.email.trim();
    if identifier.is_empty() || payload.password.is_empty() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Email/username and password are required",
        ));
    }

    let user = get_user_by_email(&state.pool, identifier)
        .await
        .map_err(|e| {
            tracing::error!("Database error looking up user: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "Database error")
        })?;
    let Some(user) = user else {
        return Err(error(StatusCode::UNAUTHORIZED, "Invalid credentials"));
    };

    let valid = verify_password(&payload.password, &user.password_hash).map_err(|e| {
        tracing::error!("Password verification failed: {}", e);
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Password verification failed",
        )
    })?;
    if !valid {
        return Err(error(StatusCode::UNAUTHORIZED, "Invalid credentials"));
    }

    touch_user(&state.pool, user.id, "login")
        .await
        .map_err(|e| {
            tracing::error!("Failed to log login event: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to record login")
        })?;

    let token = create_user_token(
        user.id,
        &user.email,
        &user.username,
        user.is_premium,
        &state.jwt_secret,
    )
    .map_err(|e| {
        tracing::error!("Token creation failed: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Token creation failed")
    })?;

    Ok(Json(AuthResponse {
        token,
        user_id: user.id.to_string(),
        email: user.email,
        username: user.username,
        is_premium: user.is_premium,
    }))
}
