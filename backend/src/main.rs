mod ai;
mod app_state;
mod auth;
mod db;
mod handlers;
mod models;
mod storage;

use crate::ai::embeddings::NeonAIGatewayEmbeddingProvider;
use crate::ai::groq::GroqProvider;
use crate::ai::router::AIRouter;
use crate::app_state::{AppState, RateLimiter};
use crate::auth::validate_token;
use crate::db::{create_pool, run_migrations};
use crate::handlers::{
    admin, admin_html, auth as handler_auth, chat, conversations, guest, payment, user, web,
    webhook,
};
use crate::models::{ErrorResponse, HealthResponse};
use crate::storage::s3::S3Storage;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use std::sync::Arc;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use uuid::Uuid;

async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
    })
}

async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    let token = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    let Some(token) = token else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse::new("Missing authorization header")),
        )
            .into_response();
    };
    let claims = match validate_token(token, &state.jwt_secret) {
        Ok(claims) => claims,
        Err(e) => {
            tracing::warn!("JWT validation failed: {}", e);
            return (
                StatusCode::UNAUTHORIZED,
                Json(ErrorResponse::new("Invalid or expired token")),
            )
                .into_response();
        }
    };
    // A deleted user's old token must not reach protected handlers.
    if let Some(user_id) = &claims.user_id {
        let Ok(id) = Uuid::parse_str(user_id) else {
            return (
                StatusCode::UNAUTHORIZED,
                Json(ErrorResponse::new("Invalid or expired token")),
            )
                .into_response();
        };
        match crate::db::queries::get_user_by_id(&state.pool, id).await {
            Ok(Some(_)) => {}
            Ok(None) => {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(ErrorResponse::new("Account no longer exists")),
                )
                    .into_response();
            }
            Err(e) => {
                tracing::error!("User existence check failed: {}", e);
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorResponse::new("Database error")),
                )
                    .into_response();
            }
        }
    }
    next.run(request).await
}

async fn admin_middleware(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_string();
    let token = headers
        .get("cookie")
        .and_then(|v| v.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|cookie| {
                let (name, value) = cookie.trim().split_once('=')?;
                (name == "cortexa_admin").then(|| value.to_string())
            })
        });
    let authenticated = token
        .as_deref()
        .and_then(|token| validate_token(token, &state.jwt_secret).ok())
        .map(|claims| claims.role == "admin")
        .unwrap_or(false);
    if authenticated {
        return next.run(request).await;
    }
    if path.starts_with("/api/admin") {
        (
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse::new("Admin authentication required")),
        )
            .into_response()
    } else {
        Redirect::to("/admin/login").into_response()
    }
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

    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let pool = match create_pool(&database_url).await {
        Ok(pool) => pool,
        Err(e) => {
            tracing::error!("Failed to create database pool: {}", e);
            std::process::exit(1);
        }
    };
    if let Err(e) = run_migrations(&pool).await {
        tracing::error!("Database migration failed: {}", e);
        std::process::exit(1);
    }
    tracing::info!("Database migrations applied successfully");

    let s3 = Arc::new(
        S3Storage::new(
            &std::env::var("AWS_ENDPOINT_URL_S3").expect("AWS_ENDPOINT_URL_S3 must be set"),
            &std::env::var("AWS_REGION").expect("AWS_REGION must be set"),
            &std::env::var("AWS_ACCESS_KEY_ID").expect("AWS_ACCESS_KEY_ID must be set"),
            &std::env::var("AWS_SECRET_ACCESS_KEY").expect("AWS_SECRET_ACCESS_KEY must be set"),
            &std::env::var("NEON_BUCKET_NAME").expect("NEON_BUCKET_NAME must be set"),
        )
        .await?,
    );

    let groq_api_key = std::env::var("GROQ_API_KEY").expect("GROQ_API_KEY must be set");
    // A single configured provider: fallback to a second identical Groq client would only
    // duplicate the same failing request. A distinct provider can be added here later.
    let ai_router = Arc::new(AIRouter::new(Box::new(GroqProvider::new(groq_api_key))));
    let embedding_provider = Arc::new(NeonAIGatewayEmbeddingProvider::new(
        std::env::var("NEON_AI_GATEWAY_ENDPOINT")
            .unwrap_or_else(|_| "https://api.neon.tech/ai/embeddings".to_string()),
        std::env::var("NEON_AI_GATEWAY_API_KEY").unwrap_or_default(),
    ));
    let jwt_secret = std::env::var("JWT_SECRET")
        .unwrap_or_else(|_| "cortexa-dev-jwt-secret-change-in-production".to_string());

    let state = Arc::new(AppState {
        pool,
        s3,
        ai_router,
        jwt_secret,
        embedding_provider,
        rate: Arc::new(RateLimiter::new()),
    });

    let public_routes = Router::new()
        .route("/", get(web::index))
        .route("/app.css", get(web::stylesheet))
        .route("/app.js", get(web::javascript))
        .route("/favicon.ico", get(web::favicon))
        .route("/health", get(health_handler))
        .route("/api/auth/register", post(handler_auth::register))
        .route("/api/auth/login", post(handler_auth::login))
        .route("/api/guest/session", post(guest::guest_session))
        .route("/api/webhook/paystack", post(webhook::webhook))
        .route(
            "/admin/login",
            get(admin_html::admin_login_get).post(admin_html::admin_login_post),
        )
        .with_state(state.clone());

    let user_routes = Router::new()
        .route("/api/chat", post(chat::chat))
        .route(
            "/api/conversations",
            get(conversations::list).post(conversations::create),
        )
        .route(
            "/api/conversations/:id",
            get(conversations::detail)
                .patch(conversations::update)
                .delete(conversations::delete),
        )
        .route(
            "/api/conversations/:id/messages",
            get(conversations::messages),
        )
        .route("/api/user/status", get(user::user_status))
        .route(
            "/api/user/profile",
            get(user::get_profile).patch(user::update_profile),
        )
        .route("/api/user/password", post(user::change_password))
        .route(
            "/api/user/account",
            axum::routing::delete(user::delete_account),
        )
        .route("/api/memories", get(user::memories))
        .route("/api/initialize-payment", post(payment::initialize_payment))
        .route(
            "/api/migrate-guest-history",
            post(payment::migrate_guest_history_handler),
        )
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .with_state(state.clone());

    let admin_routes = Router::new()
        .route("/admin", get(admin_html::dashboard))
        .route("/admin/users/:id", get(admin_html::user_detail))
        .route(
            "/admin/users/:id/delete",
            axum::routing::post(admin_html::admin_delete_user_form),
        )
        .route("/admin/events", get(admin_html::events))
        .route("/admin/traffic", get(admin_html::traffic_redirect))
        .route("/admin/stats/:metric", get(admin_html::drilldown_page))
        .route("/api/admin/stats", get(admin::admin_stats))
        .route(
            "/api/admin/stats/:metric/items",
            get(admin::admin_stats_items),
        )
        .route("/api/admin/users", get(admin::admin_users))
        .route(
            "/api/admin/users/:id",
            get(admin::admin_user_detail).delete(admin::admin_delete_user),
        )
        .route("/api/admin/events", get(admin::admin_events))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            admin_middleware,
        ))
        .with_state(state);

    let app = public_routes
        .merge(user_routes)
        .merge(admin_routes)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http());

    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".to_string());
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{}", port)).await?;
    tracing::info!("Cortexa backend listening on port {}", port);
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;
    Ok(())
}
