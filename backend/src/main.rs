#![allow(warnings)]

mod ai;
mod app_state;
mod auth;
mod db;
mod handlers;
mod models;
mod storage;

use crate::ai::groq::GroqProvider;
use crate::ai::router::AIRouter;
use crate::ai::embeddings::NeonAIGatewayEmbeddingProvider;
use crate::app_state::AppState;
use crate::auth::validate_token;
use crate::db::{create_pool, run_migrations};
use crate::db::queries;
use crate::handlers::{auth as handler_auth, chat, user, payment, webhook, admin};
use crate::models::HealthResponse;
use crate::storage::s3::S3Storage;
use axum::{
    routing::{get, post},
    extract::State,
    Router,
    middleware,
    http::{HeaderMap, StatusCode},
    Json,
};
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
    })
}

async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, StatusCode> {
    let path = request.uri().path();
    if path.starts_with("/api/auth/")
        || path == "/api/webhook/paystack"
        || path == "/health"
        || path.starts_with("/api/admin/")
    {
        return Ok(next.run(request).await);
    }

    let token = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| StatusCode::UNAUTHORIZED)?;

    let _claims = match validate_token(&token, &state.jwt_secret) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("JWT validation failed: {}", e);
            return Err(StatusCode::UNAUTHORIZED);
        }
    };

    Ok(next.run(request).await)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();

    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let database_url = std::env::var("DATABASE_URL")
        .expect("DATABASE_URL must be set");
    let pool = match create_pool(&database_url).await {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("Failed to create database pool: {}", e);
            return Err(e.into());
        }
    };
    if let Err(e) = run_migrations(&pool).await {
        tracing::error!("Migration failed: {}", e);
    }

    let s3_endpoint = std::env::var("AWS_ENDPOINT_URL_S3")
        .expect("AWS_ENDPOINT_URL_S3 must be set");
    let s3_region = std::env::var("AWS_REGION")
        .expect("AWS_REGION must be set");
    let s3_access_key = std::env::var("AWS_ACCESS_KEY_ID")
        .expect("AWS_ACCESS_KEY_ID must be set");
    let s3_secret_key = std::env::var("AWS_SECRET_ACCESS_KEY")
        .expect("AWS_SECRET_ACCESS_KEY must be set");
    let s3_bucket = std::env::var("NEON_BUCKET_NAME")
        .expect("NEON_BUCKET_NAME must be set");

    let s3 = match S3Storage::new(
        &s3_endpoint,
        &s3_region,
        &s3_access_key,
        &s3_secret_key,
        &s3_bucket,
    ).await {
        Ok(s) => Arc::new(s),
        Err(e) => {
            tracing::error!("Failed to create S3 storage: {}", e);
            return Err(e.into());
        }
    };

    let groq_api_key = std::env::var("GROQ_API_KEY")
        .expect("GROQ_API_KEY must be set");

    let primary = GroqProvider::new(groq_api_key.clone());
    let fallback = GroqProvider::new(groq_api_key);

    let ai_router = Arc::new(AIRouter::new(
        Box::new(primary),
        Box::new(fallback),
    ));

    let neon_endpoint = std::env::var("NEON_AI_GATEWAY_ENDPOINT")
        .unwrap_or_else(|_| "https://api.neon.tech/ai/embeddings".to_string());
    let neon_api_key = std::env::var("NEON_AI_GATEWAY_API_KEY")
        .unwrap_or_else(|_| "".to_string());

    let embedding_provider = Arc::new(NeonAIGatewayEmbeddingProvider::new(
        neon_endpoint,
        neon_api_key,
    ));

    let jwt_secret = std::env::var("JWT_SECRET")
        .unwrap_or_else(|_| "cortexa-dev-jwt-secret-change-in-production".to_string());

    let state = Arc::new(AppState {
        pool,
        s3,
        ai_router,
        jwt_secret,
        embedding_provider,
    });

    let state_clone = state.clone();

    let protected_routes = Router::new()
        .route("/api/chat", post(chat::chat))
        .route("/api/user/status", get(user::user_status))
        .route("/api/memories", get(user::memories))
        .route("/api/initialize-payment", post(payment::initialize_payment))
        .route("/api/migrate-guest-history", post(payment::migrate_guest_history_handler))
        .route("/api/admin/stats", get(admin::admin_stats))
        .route("/api/admin/users", get(admin::admin_users))
        .route_layer(middleware::from_fn_with_state(state_clone.clone(), auth_middleware))
        .with_state(state_clone);

    let public_routes = Router::new()
        .route("/api/auth/register", post(handler_auth::register))
        .route("/api/auth/login", post(handler_auth::login))
        .route("/api/webhook/paystack", post(webhook::webhook))
        .route("/health", get(health_handler))
        .with_state(state);

    let app = public_routes
        .merge(protected_routes)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".to_string());
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port)).await?;
    tracing::info!("Server listening on port {}", port);

    axum::serve(listener, app).await?;

    Ok(())
}
