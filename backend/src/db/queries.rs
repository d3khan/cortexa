use crate::models::*;
use sqlx::postgres::PgPool;
use sqlx::{Postgres, QueryBuilder};
use uuid::Uuid;

pub async fn register_user(
    pool: &PgPool,
    email: &str,
    username: &str,
    password_hash: &str,
    guest: Option<(Uuid, Vec<ChatMessage>)>,
) -> Result<User, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let user = sqlx::query_as::<_, User>(
        r#"INSERT INTO users (email, username, password_hash, last_active)
           VALUES ($1, $2, $3, NOW())
           RETURNING id, email, username, password_hash, is_premium, premium_expires_at,
                     daily_uploads, total_uploads, last_reset, last_active, created_at"#,
    )
    .bind(email)
    .bind(username)
    .bind(password_hash)
    .fetch_one(&mut *tx)
    .await?;

    if let Some((guest_id, messages)) = guest {
        if !messages.is_empty() {
            let messages_json = serde_json::to_value(&messages).unwrap_or(serde_json::Value::Array(vec![]));
            sqlx::query("INSERT INTO chat_history (user_id, messages) VALUES ($1, $2)")
                .bind(user.id)
                .bind(messages_json)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("UPDATE usage_events SET user_id = $1 WHERE guest_id = $2")
            .bind(user.id)
            .bind(guest_id)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query("INSERT INTO usage_events (user_id, event, meta) VALUES ($1, 'register', $2)")
        .bind(user.id)
        .bind(serde_json::json!({"username": user.username}))
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(user)
}

pub async fn get_user_by_email(
    pool: &PgPool,
    email: &str,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as::<_, User>(
        r#"SELECT id, email, username, password_hash, is_premium, premium_expires_at,
                  daily_uploads, total_uploads, last_reset, last_active, created_at
           FROM users WHERE email = $1 OR username = $1"#,
    )
    .bind(email)
    .fetch_optional(pool)
    .await
}

pub async fn get_user_by_id(pool: &PgPool, user_id: Uuid) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as::<_, User>(
        r#"SELECT id, email, username, password_hash, is_premium, premium_expires_at,
                  daily_uploads, total_uploads, last_reset, last_active, created_at
           FROM users WHERE id = $1"#,
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

pub async fn upsert_guest_session(pool: &PgPool, device_id: &str) -> Result<Uuid, sqlx::Error> {
    let row: (Uuid,) = sqlx::query_as(
        r#"INSERT INTO guest_sessions (device_id) VALUES ($1)
           ON CONFLICT (device_id) DO UPDATE SET device_id = EXCLUDED.device_id
           RETURNING id"#,
    )
    .bind(device_id)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

/// Atomically increments a guest's message count. Returns None when the limit (20) is reached.
pub async fn increment_guest_message(pool: &PgPool, guest_id: Uuid) -> Result<Option<i32>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let row: Option<(i32,)> = sqlx::query_as("SELECT message_count FROM guest_sessions WHERE id = $1 FOR UPDATE")
        .bind(guest_id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some((count,)) = row else {
        tx.rollback().await?;
        return Ok(None);
    };
    if count >= 20 {
        tx.rollback().await?;
        return Ok(None);
    }
    sqlx::query("UPDATE guest_sessions SET message_count = message_count + 1 WHERE id = $1")
        .bind(guest_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO usage_events (guest_id, event) VALUES ($1, 'chat')")
        .bind(guest_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(count + 1))
}

pub async fn save_chat_history(pool: &PgPool, user_id: Uuid, messages: &serde_json::Value) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO chat_history (user_id, messages) VALUES ($1, $2)")
        .bind(user_id)
        .bind(messages)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn save_guest_chat_history(pool: &PgPool, guest_id: Uuid, messages: &serde_json::Value) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO usage_events (guest_id, event, meta) VALUES ($1, 'guest_message', $2)")
        .bind(guest_id)
        .bind(messages)
        .execute(pool)
        .await?;
    Ok(())
}

/// Enforces daily upload limits for registered users. Free=3, Premium=15.
pub async fn check_and_increment_upload(pool: &PgPool, user_id: Uuid) -> Result<Option<(i32, i32)>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let user: Option<User> = sqlx::query_as(
        r#"SELECT id, email, username, password_hash, is_premium, premium_expires_at,
                  daily_uploads, total_uploads, last_reset, last_active, created_at
           FROM users WHERE id = $1 FOR UPDATE"#,
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(user) = user else {
        tx.rollback().await?;
        return Ok(None);
    };

    let today = chrono::Utc::now().date_naive();
    let limit = if user.is_premium { 15 } else { 3 };
    let uploads = if user.last_reset != today { 0 } else { user.daily_uploads };
    if uploads >= limit {
        tx.rollback().await?;
        return Ok(None);
    }

    sqlx::query(
        r#"UPDATE users
           SET daily_uploads = $2, total_uploads = total_uploads + 1,
               last_reset = $3, last_active = NOW()
           WHERE id = $1"#,
    )
    .bind(user_id)
    .bind(uploads + 1)
    .bind(today)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO usage_events (user_id, event) VALUES ($1, 'upload')")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some((uploads + 1, user.total_uploads + 1)))
}

pub async fn touch_user(pool: &PgPool, user_id: Uuid, event: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET last_active = NOW() WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await?;
    log_usage_event(pool, Some(user_id), None, event, None).await
}

pub async fn log_usage_event(
    pool: &PgPool,
    user_id: Option<Uuid>,
    guest_id: Option<Uuid>,
    event: &str,
    meta: Option<serde_json::Value>,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO usage_events (user_id, guest_id, event, meta) VALUES ($1, $2, $3, $4)")
        .bind(user_id)
        .bind(guest_id)
        .bind(event)
        .bind(meta)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_user_status(pool: &PgPool, user_id: Uuid) -> Result<Option<UserStatusResponse>, sqlx::Error> {
    let user = get_user_by_id(pool, user_id).await?;
    let Some(user) = user else { return Ok(None) };
    let today = chrono::Utc::now().date_naive();
    let uploads = if user.last_reset != today { 0 } else { user.daily_uploads };
    let limit = if user.is_premium { 15 } else { 3 };
    Ok(Some(UserStatusResponse {
        is_premium: user.is_premium,
        daily_uploads: uploads,
        daily_upload_limit: limit,
        total_uploads: user.total_uploads,
    }))
}

pub async fn count_user_messages(pool: &PgPool, user_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM chat_history WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(pool)
        .await
}

pub async fn insert_memory(
    pool: &PgPool,
    user_id: Uuid,
    fact: &str,
    category: Option<&str>,
    embedding: &[f32],
) -> Result<(), sqlx::Error> {
    let vector = pgvector::Vector::from(embedding.to_vec());
    sqlx::query("INSERT INTO user_memories (user_id, fact, category, embedding) VALUES ($1, $2, $3, $4)")
        .bind(user_id)
        .bind(fact)
        .bind(category)
        .bind(vector)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn search_memories_recent(
    pool: &PgPool,
    user_id: Uuid,
    embedding: &[f32],
    limit: i64,
) -> Result<Vec<MemorySummary>, sqlx::Error> {
    let vector = pgvector::Vector::from(embedding.to_vec());
    sqlx::query_as::<_, MemorySummary>(
        r#"SELECT fact, category FROM user_memories
           WHERE user_id = $1 AND embedding IS NOT NULL AND created_at > NOW() - INTERVAL '30 days'
           ORDER BY embedding <=> $2
           LIMIT $3"#,
    )
    .bind(user_id)
    .bind(vector)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn search_memories_full(
    pool: &PgPool,
    user_id: Uuid,
    embedding: &[f32],
    limit: i64,
) -> Result<Vec<MemorySummary>, sqlx::Error> {
    let vector = pgvector::Vector::from(embedding.to_vec());
    sqlx::query_as::<_, MemorySummary>(
        r#"SELECT fact, category FROM user_memories
           WHERE user_id = $1 AND embedding IS NOT NULL
           ORDER BY embedding <=> $2
           LIMIT $3"#,
    )
    .bind(user_id)
    .bind(vector)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn migrate_guest_history(
    pool: &PgPool,
    user_id: Uuid,
    guest_id: Uuid,
    messages: &[ChatMessage],
) -> Result<usize, sqlx::Error> {
    let mut tx = pool.begin().await?;
    if !messages.is_empty() {
        let messages_json = serde_json::to_value(messages).unwrap_or(serde_json::Value::Array(vec![]));
        sqlx::query("INSERT INTO chat_history (user_id, messages) VALUES ($1, $2)")
            .bind(user_id)
            .bind(messages_json)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE usage_events SET user_id = $1 WHERE guest_id = $2")
        .bind(user_id)
        .bind(guest_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO usage_events (user_id, event, meta) VALUES ($1, 'guest_history_migrated', $2)")
        .bind(user_id)
        .bind(serde_json::json!({"guest_id": guest_id, "messages": messages.len()}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(messages.len())
}

pub async fn update_user_premium(pool: &PgPool, user_id: Uuid, expires: chrono::DateTime<chrono::Utc>) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET is_premium = true, premium_expires_at = $2 WHERE id = $1")
        .bind(user_id)
        .bind(expires)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_admin_stats(pool: &PgPool) -> Result<AdminStatsResponse, sqlx::Error> {
    let total_users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users").fetch_one(pool).await?;
    let total_premium: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE is_premium").fetch_one(pool).await?;
    let messages_today: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_history WHERE created_at::date = CURRENT_DATE").fetch_one(pool).await?;
    let total_messages: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_history").fetch_one(pool).await?;
    let uploads_today: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(daily_uploads), 0) FROM users WHERE last_reset = CURRENT_DATE").fetch_one(pool).await?;
    let total_uploads: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(total_uploads), 0) FROM users").fetch_one(pool).await?;
    let active_guest_sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM guest_sessions WHERE message_count > 0").fetch_one(pool).await?;
    let events_today: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM usage_events WHERE created_at::date = CURRENT_DATE").fetch_one(pool).await?;
    Ok(AdminStatsResponse {
        total_users,
        total_premium,
        messages_today,
        total_messages,
        uploads_today,
        total_uploads,
        active_guest_sessions,
        events_today,
    })
}

pub async fn search_admin_users(pool: &PgPool, search: &str, limit: i64, offset: i64) -> Result<Vec<AdminUserRow>, sqlx::Error> {
    sqlx::query_as::<_, AdminUserRow>(
        r#"SELECT id, email, username, is_premium, daily_uploads, total_uploads, last_active, created_at
           FROM users
           WHERE email ILIKE $1 OR username ILIKE $1
           ORDER BY created_at DESC NULLS LAST
           LIMIT $2 OFFSET $3"#,
    )
    .bind(format!("%{}%", search))
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
}

pub async fn get_admin_user_detail(pool: &PgPool, user_id: Uuid) -> Result<Option<AdminUserDetailResponse>, sqlx::Error> {
    let user = sqlx::query_as::<_, AdminUserRow>(
        r#"SELECT id, email, username, is_premium, daily_uploads, total_uploads, last_active, created_at
           FROM users WHERE id = $1"#,
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    let Some(user) = user else { return Ok(None) };
    let message_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_history WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    let memory_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_memories WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    let recent_events = sqlx::query_as::<_, AdminEventRow>(
        r#"SELECT id, user_id, guest_id, event, meta, created_at FROM usage_events
           WHERE user_id = $1 ORDER BY created_at DESC NULLS LAST LIMIT 20"#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(AdminUserDetailResponse { user, message_count, memory_count, recent_events }))
}

pub async fn search_admin_events(
    pool: &PgPool,
    event: Option<String>,
    user_id: Option<Uuid>,
    from: Option<chrono::DateTime<chrono::Utc>>,
    to: Option<chrono::DateTime<chrono::Utc>>,
    limit: i64,
) -> Result<Vec<AdminEventRow>, sqlx::Error> {
    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
        "SELECT id, user_id, guest_id, event, meta, created_at FROM usage_events WHERE 1=1",
    );
    if let Some(event) = event {
        qb.push(" AND event = ").push_bind(event);
    }
    if let Some(user_id) = user_id {
        qb.push(" AND user_id = ").push_bind(user_id);
    }
    if let Some(from) = from {
        qb.push(" AND created_at >= ").push_bind(from);
    }
    if let Some(to) = to {
        qb.push(" AND created_at <= ").push_bind(to);
    }
    qb.push(" ORDER BY created_at DESC NULLS LAST LIMIT ").push_bind(limit);
    qb.build_query_as::<AdminEventRow>().fetch_all(pool).await
}
