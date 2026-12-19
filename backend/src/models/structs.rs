use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub password_hash: String,
    pub is_premium: bool,
    pub premium_expires_at: Option<DateTime<Utc>>,
    pub daily_uploads: i32,
    pub total_uploads: i32,
    pub last_reset: chrono::NaiveDate,
    pub last_active: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub attachment_name: Option<String>,
    #[serde(default)]
    pub attachment_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    pub role: String,
    pub user_id: Option<String>,
    pub guest_id: Option<String>,
    pub username: Option<String>,
    pub is_premium: bool,
    pub exp: usize,
}

#[derive(Debug, Serialize)]
pub struct AuthResponse {
    pub token: String,
    pub user_id: String,
    pub email: String,
    pub username: String,
    pub is_premium: bool,
}

#[derive(Debug, Serialize)]
pub struct GuestSessionResponse {
    pub token: String,
    pub guest_id: String,
}

#[derive(Debug, Serialize)]
pub struct UserStatusResponse {
    pub is_premium: bool,
    pub daily_uploads: i32,
    pub daily_upload_limit: i32,
    pub total_uploads: i32,
}

#[derive(Debug, Serialize)]
pub struct MemoriesResponse {
    pub memories: Vec<MemorySummary>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct MemorySummary {
    pub fact: String,
    pub category: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct InitializePaymentResponse {
    pub checkout_url: String,
}

#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    pub error: String,
}

impl ErrorResponse {
    pub fn new(message: &str) -> Self {
        Self {
            error: message.to_string(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct GuestSessionRequest {
    pub device_id: String,
}

#[derive(Debug, Deserialize)]
pub struct MigrateGuestHistoryRequest {
    pub guest_id: Uuid,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Serialize)]
pub struct MigrateGuestHistoryResponse {
    pub migrated: usize,
}

#[derive(Debug, Serialize, FromRow)]
pub struct AdminStatsResponse {
    pub total_users: i64,
    pub total_premium: i64,
    pub messages_today: i64,
    pub total_messages: i64,
    pub uploads_today: i64,
    pub total_uploads: i64,
    pub active_guest_sessions: i64,
    pub events_today: i64,
}

#[derive(Debug, Serialize, FromRow)]
pub struct AdminUserRow {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub is_premium: bool,
    pub premium_expires_at: Option<DateTime<Utc>>,
    pub daily_uploads: i32,
    pub total_uploads: i32,
    pub last_reset: chrono::NaiveDate,
    pub last_active: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct AdminEventRow {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub guest_id: Option<Uuid>,
    pub event: String,
    pub meta: Option<serde_json::Value>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ConversationSummary {
    pub id: Uuid,
    pub title: String,
    pub is_pinned: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub message_count: i64,
}

#[derive(Debug, Serialize)]
pub struct ConversationDetail {
    #[serde(flatten)]
    pub summary: ConversationSummary,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationInput {
    pub title: String,
    pub is_pinned: bool,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub messages: Vec<ChatMessage>,
}

#[derive(Debug, Serialize)]
pub struct UserProfileResponse {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub is_premium: bool,
    pub premium_expires_at: Option<DateTime<Utc>>,
    pub daily_uploads: i32,
    pub daily_upload_limit: i32,
    pub total_uploads: i32,
    pub last_active: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AdminConversation {
    pub id: Uuid,
    pub title: String,
    pub is_pinned: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub messages: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AdminMemoryRow {
    pub fact: String,
    pub category: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct AdminUserDetailResponse {
    pub user: AdminUserRow,
    pub message_count: i64,
    pub memory_count: i64,
    pub conversations: Vec<AdminConversation>,
    pub memories: Vec<AdminMemoryRow>,
    pub recent_events: Vec<AdminEventRow>,
}

#[derive(Debug, Serialize)]
pub struct AdminDrilldownResponse {
    pub metric: String,
    pub title: String,
    pub description: String,
    pub total: i64,
    pub limit: i64,
    pub offset: i64,
    pub items: Vec<serde_json::Value>,
}
