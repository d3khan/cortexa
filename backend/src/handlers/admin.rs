use crate::app_state::AppState;
use crate::db::queries::{
    delete_user_data, get_admin_stats, get_admin_user_detail, search_admin_events,
    search_admin_users,
};
use crate::handlers::{error, ApiError};
use crate::models::{
    AdminDrilldownResponse, AdminEventRow, AdminStatsResponse, AdminUserDetailResponse,
    AdminUserRow,
};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize)]
pub struct AdminUsersQuery {
    pub search: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Deserialize)]
pub struct AdminEventsQuery {
    pub event: Option<String>,
    pub user_id: Option<Uuid>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Deserialize)]
pub struct DrilldownQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

pub async fn admin_stats(
    State(state): State<Arc<AppState>>,
) -> Result<Json<AdminStatsResponse>, ApiError> {
    get_admin_stats(&state.pool).await.map(Json).map_err(|e| {
        tracing::error!("Admin stats error: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to fetch stats")
    })
}

pub async fn admin_users(
    State(state): State<Arc<AppState>>,
    Query(query): Query<AdminUsersQuery>,
) -> Result<Json<Vec<AdminUserRow>>, ApiError> {
    let search = query.search.unwrap_or_default();
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    search_admin_users(&state.pool, &search, limit, offset)
        .await
        .map(Json)
        .map_err(|e| {
            tracing::error!("Admin users error: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to fetch users")
        })
}

pub async fn admin_user_detail(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<Uuid>,
) -> Result<Json<AdminUserDetailResponse>, ApiError> {
    let detail = get_admin_user_detail(&state.pool, user_id)
        .await
        .map_err(|e| {
            tracing::error!("Admin user detail error: {}", e);
            error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to fetch user")
        })?;
    detail
        .map(Json)
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "User not found"))
}

pub async fn admin_events(
    State(state): State<Arc<AppState>>,
    Query(query): Query<AdminEventsQuery>,
) -> Result<Json<Vec<AdminEventRow>>, ApiError> {
    let from = parse_date(query.from);
    let to = parse_date(query.to);
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let offset = query.offset.unwrap_or(0).max(0);
    search_admin_events(
        &state.pool,
        query.event,
        query.user_id,
        from,
        to,
        limit,
        offset,
    )
    .await
    .map(Json)
    .map_err(|e| {
        tracing::error!("Admin events error: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to fetch events")
    })
}

pub async fn admin_delete_user(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let deleted = delete_user_data(&state.pool, user_id).await.map_err(|e| {
        tracing::error!("Admin user delete error: {}", e);
        error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete user")
    })?;
    if deleted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(error(StatusCode::NOT_FOUND, "User not found"))
    }
}

pub async fn admin_stats_items(
    State(state): State<Arc<AppState>>,
    Path(metric): Path<String>,
    Query(query): Query<DrilldownQuery>,
) -> Result<Json<AdminDrilldownResponse>, ApiError> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    crate::db::queries::admin_drilldown(&state.pool, &metric, limit, offset)
        .await
        .map(Json)
        .map_err(|e| {
            tracing::error!("Admin drilldown error: {}", e);
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to fetch drilldown",
            )
        })
}

fn parse_date(value: Option<String>) -> Option<DateTime<Utc>> {
    value
        .and_then(|v| DateTime::parse_from_rfc3339(&v).ok())
        .map(|d| d.with_timezone(&Utc))
}
