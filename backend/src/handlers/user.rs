use crate::ai::embeddings::EmbeddingProvider;
use crate::app_state::AppState;
use crate::auth::{create_user_token, hash_password, verify_password};
use crate::db::queries::{
    delete_user_data, get_user_by_id, get_user_profile, get_user_status, log_usage_event,
    search_memories_recent, update_user_password, update_user_profile,
};
use crate::handlers::{claims, error, ApiError};
use crate::models::{MemoriesResponse, UserProfileResponse, UserStatusResponse};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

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

#[derive(Serialize)]
pub struct AuthTokens {
    pub token: String,
    pub user_id: Uuid,
    pub email: String,
    pub username: String,
    pub is_premium: bool,
}

pub async fn get_profile(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<UserProfileResponse>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;
    let profile = get_user_profile(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("Failed to load profile: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load profile")
    })?;
    profile
        .map(Json)
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "User not found"))
}

#[derive(Deserialize)]
pub struct UpdateProfilePayload {
    pub email: Option<String>,
    pub username: Option<String>,
    pub current_password: String,
}

pub async fn update_profile(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<UpdateProfilePayload>,
) -> Result<Json<AuthTokens>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;

    let email = payload
        .email
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty());
    let username = payload
        .username
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty());
    if email.is_none() && username.is_none() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Provide an email or username to update",
        ));
    }
    if let Some(email) = email {
        if !email.contains('@') || email.len() > 254 {
            return Err(error(StatusCode::BAD_REQUEST, "A valid email is required"));
        }
    }
    if let Some(username) = username {
        if username.chars().count() < 2 || username.chars().count() > 40 {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "Username must be between 2 and 40 characters",
            ));
        }
    }

    let user = get_user_by_id(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("Failed to load user for profile update: {}", e);
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update profile",
        )
    })?;
    let Some(user) = user else {
        return Err(error(StatusCode::NOT_FOUND, "User not found"));
    };
    if !verify_password(&payload.current_password, &user.password_hash).map_err(|_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to verify password",
        )
    })? {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            "Current password is incorrect",
        ));
    }

    let new_email = email.unwrap_or(&user.email);
    let new_username = username.unwrap_or(&user.username);
    let updated = update_user_profile(&state.pool, user_id, new_email, new_username)
        .await
        .map_err(|e| {
            tracing::error!("Failed to update profile: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update profile",
            )
        })?;
    let Some(updated) = updated else {
        return Err(error(
            StatusCode::CONFLICT,
            "Email or username is already registered",
        ));
    };

    let token = create_user_token(
        updated.id,
        &updated.email,
        &updated.username,
        updated.is_premium,
        &state.jwt_secret,
    )
    .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "Token creation failed"))?;
    log_usage_event(&state.pool, Some(user_id), None, "profile_updated", None)
        .await
        .ok();

    Ok(Json(AuthTokens {
        token,
        user_id: updated.id,
        email: updated.email,
        username: updated.username,
        is_premium: updated.is_premium,
    }))
}

#[derive(Deserialize)]
pub struct ChangePasswordPayload {
    pub current_password: String,
    pub new_password: String,
    pub confirm_password: String,
}

pub async fn change_password(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<ChangePasswordPayload>,
) -> Result<Json<AuthTokens>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;

    if payload.new_password.len() < 8 {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Password must be at least 8 characters",
        ));
    }
    if payload.new_password != payload.confirm_password {
        return Err(error(StatusCode::BAD_REQUEST, "Passwords do not match"));
    }

    let user = get_user_by_id(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("Failed to load user for password change: {}", e);
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to change password",
        )
    })?;
    let Some(user) = user else {
        return Err(error(StatusCode::NOT_FOUND, "User not found"));
    };
    if !verify_password(&payload.current_password, &user.password_hash).map_err(|_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to verify password",
        )
    })? {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            "Current password is incorrect",
        ));
    }

    let hash = hash_password(&payload.new_password)
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to hash password"))?;
    let updated = update_user_password(&state.pool, user_id, &hash)
        .await
        .map_err(|e| {
            tracing::error!("Failed to update password: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to change password",
            )
        })?;
    if !updated {
        return Err(error(StatusCode::NOT_FOUND, "User not found"));
    }

    let token = create_user_token(
        user.id,
        &user.email,
        &user.username,
        user.is_premium,
        &state.jwt_secret,
    )
    .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "Token creation failed"))?;
    log_usage_event(&state.pool, Some(user_id), None, "password_changed", None)
        .await
        .ok();

    Ok(Json(AuthTokens {
        token,
        user_id: user.id,
        email: user.email,
        username: user.username,
        is_premium: user.is_premium,
    }))
}

#[derive(Deserialize)]
pub struct DeleteAccountPayload {
    pub current_password: String,
    pub confirmation: String,
}

pub async fn delete_account(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<DeleteAccountPayload>,
) -> Result<StatusCode, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;

    if payload.confirmation != "DELETE" {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "Type DELETE to confirm account deletion",
        ));
    }

    let user = get_user_by_id(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("Failed to load user for deletion: {}", e);
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete account",
        )
    })?;
    let Some(user) = user else {
        return Err(error(StatusCode::NOT_FOUND, "User not found"));
    };
    if !verify_password(&payload.current_password, &user.password_hash).map_err(|_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to verify password",
        )
    })? {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            "Current password is incorrect",
        ));
    }

    let deleted = delete_user_data(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("Failed to delete account: {}", e);
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete account",
        )
    })?;
    if !deleted {
        return Err(error(StatusCode::NOT_FOUND, "User not found"));
    }

    Ok(StatusCode::NO_CONTENT)
}

pub async fn user_status(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<UserStatusResponse>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;

    let status = get_user_status(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("Failed to fetch user status: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Database error")
    })?;
    match status {
        Some(s) => Ok(Json(s)),
        None => Err(error(StatusCode::NOT_FOUND, "User not found")),
    }
}

#[derive(Deserialize)]
pub struct MemoriesQuery {
    pub prompt: String,
}

pub async fn memories(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Query(query): Query<MemoriesQuery>,
) -> Result<Json<MemoriesResponse>, ApiError> {
    let (claims, _) = claims(&state, &headers)?;
    let user_id = user_id_from(&claims)?;

    let embedding = state
        .embedding_provider
        .embed(&query.prompt)
        .await
        .map_err(|e| {
            tracing::warn!("Embedding failed: {}", e);
            error(StatusCode::BAD_GATEWAY, &format!("Embedding failed: {}", e))
        })?;
    let memories = search_memories_recent(&state.pool, user_id, &embedding, 5)
        .await
        .map_err(|e| {
            tracing::error!("Memory search failed: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "Database error")
        })?;
    Ok(Json(MemoriesResponse { memories }))
}
