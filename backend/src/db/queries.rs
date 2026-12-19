use crate::models::*;
use sqlx::postgres::PgPool;
use sqlx::{Postgres, QueryBuilder};
use uuid::Uuid;

pub async fn register_user(
    pool: &PgPool,
    email: &str,
    username: &str,
    password_hash: &str,
    guest: Option<(Uuid, Vec<ConversationInput>)>,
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

    if let Some((guest_id, conversations)) = guest {
        for conversation in conversations {
            if conversation.messages.is_empty() {
                continue;
            }
            let messages_json = serde_json::to_value(&conversation.messages)
                .unwrap_or_else(|_| serde_json::Value::Array(vec![]));
            let title = conversation.title.trim();
            sqlx::query(
                r#"INSERT INTO chat_history
                       (user_id, messages, title, created_at, updated_at, is_pinned)
                   VALUES ($1, $2, $3, COALESCE($4, NOW()),
                           COALESCE($5, COALESCE($4, NOW())), $6)"#,
            )
            .bind(user.id)
            .bind(messages_json)
            .bind(if title.is_empty() { "New chat" } else { title })
            .bind(conversation.created_at)
            .bind(conversation.updated_at)
            .bind(conversation.is_pinned)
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

pub async fn get_user_by_email(pool: &PgPool, email: &str) -> Result<Option<User>, sqlx::Error> {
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
pub async fn increment_guest_message(
    pool: &PgPool,
    guest_id: Uuid,
) -> Result<Option<i32>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let row: Option<(i32,)> =
        sqlx::query_as("SELECT message_count FROM guest_sessions WHERE id = $1 FOR UPDATE")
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

pub async fn save_guest_chat_history(
    pool: &PgPool,
    guest_id: Uuid,
    messages: &serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO usage_events (guest_id, event, meta) VALUES ($1, 'guest_message', $2)",
    )
    .bind(guest_id)
    .bind(messages)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_conversations(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<ConversationSummary>, sqlx::Error> {
    sqlx::query_as::<_, ConversationSummary>(
        r#"SELECT id, title, is_pinned, created_at, updated_at,
                  jsonb_array_length(messages)::BIGINT AS message_count
           FROM chat_history
           WHERE user_id = $1
           ORDER BY is_pinned DESC, updated_at DESC, id"#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

pub async fn get_conversation(
    pool: &PgPool,
    user_id: Uuid,
    conversation_id: Uuid,
) -> Result<Option<ConversationSummary>, sqlx::Error> {
    sqlx::query_as::<_, ConversationSummary>(
        r#"SELECT id, title, is_pinned, created_at, updated_at,
                  jsonb_array_length(messages)::BIGINT AS message_count
           FROM chat_history
           WHERE id = $1 AND user_id = $2"#,
    )
    .bind(conversation_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

pub async fn get_conversation_messages(
    pool: &PgPool,
    user_id: Uuid,
    conversation_id: Uuid,
) -> Result<Option<serde_json::Value>, sqlx::Error> {
    sqlx::query_scalar("SELECT messages FROM chat_history WHERE id = $1 AND user_id = $2")
        .bind(conversation_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await
}

pub async fn create_conversation(
    pool: &PgPool,
    user_id: Uuid,
    title: Option<&str>,
) -> Result<ConversationSummary, sqlx::Error> {
    let title = title
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("New chat");
    sqlx::query_as::<_, ConversationSummary>(
        r#"INSERT INTO chat_history (user_id, messages, title, created_at, updated_at)
           VALUES ($1, '[]'::JSONB, $2, NOW(), NOW())
           RETURNING id, title, is_pinned, created_at, updated_at,
                     jsonb_array_length(messages)::BIGINT AS message_count"#,
    )
    .bind(user_id)
    .bind(title)
    .fetch_one(pool)
    .await
}

pub async fn update_conversation(
    pool: &PgPool,
    user_id: Uuid,
    conversation_id: Uuid,
    title: Option<&str>,
    is_pinned: Option<bool>,
) -> Result<Option<ConversationSummary>, sqlx::Error> {
    let title = title.map(str::trim).filter(|value| !value.is_empty());
    sqlx::query_as::<_, ConversationSummary>(
        r#"UPDATE chat_history
           SET title = COALESCE($3, title),
               is_pinned = COALESCE($4, is_pinned)
           WHERE id = $1 AND user_id = $2
           RETURNING id, title, is_pinned, created_at, updated_at,
                     jsonb_array_length(messages)::BIGINT AS message_count"#,
    )
    .bind(conversation_id)
    .bind(user_id)
    .bind(title)
    .bind(is_pinned)
    .fetch_optional(pool)
    .await
}

pub async fn delete_conversation(
    pool: &PgPool,
    user_id: Uuid,
    conversation_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM chat_history WHERE id = $1 AND user_id = $2")
        .bind(conversation_id)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn append_conversation_messages(
    pool: &PgPool,
    user_id: Uuid,
    conversation_id: Uuid,
    messages: &serde_json::Value,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        r#"WITH updated AS (
               UPDATE chat_history
               SET messages = messages || $2::JSONB,
                   updated_at = NOW(),
                   title = CASE
                       WHEN title <> 'New chat' THEN title
                       ELSE COALESCE(
                           NULLIF(TRIM(LEFT($2::JSONB -> 0 ->> 'content', 80)), ''),
                           NULLIF(TRIM(LEFT($2::JSONB -> 0 ->> 'attachment_name', 80)), ''),
                           'Image chat',
                           'New chat'
                       )
                   END
               WHERE id = $1 AND user_id = $3
               RETURNING title
           )
           SELECT title FROM updated"#,
    )
    .bind(conversation_id)
    .bind(messages)
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

/// Enforces daily upload limits for registered users. Free=3, Premium=15.
pub async fn check_and_increment_upload(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Option<(i32, i32)>, sqlx::Error> {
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
    let uploads = if user.last_reset != today {
        0
    } else {
        user.daily_uploads
    };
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
    tx.commit().await?;
    Ok(Some((uploads + 1, user.total_uploads + 1)))
}

pub async fn refund_upload(
    pool: &PgPool,
    user_id: Uuid,
    reserved_on: chrono::NaiveDate,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"UPDATE users
           SET daily_uploads = CASE
                   WHEN last_reset = $2 THEN GREATEST(daily_uploads - 1, 0)
                   ELSE daily_uploads
               END,
               total_uploads = GREATEST(total_uploads - 1, 0)
           WHERE id = $1"#,
    )
    .bind(user_id)
    .bind(reserved_on)
    .execute(pool)
    .await?;
    Ok(())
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
    sqlx::query(
        "INSERT INTO usage_events (user_id, guest_id, event, meta) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(guest_id)
    .bind(event)
    .bind(meta)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_user_status(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Option<UserStatusResponse>, sqlx::Error> {
    let user = get_user_by_id(pool, user_id).await?;
    let Some(user) = user else { return Ok(None) };
    let today = chrono::Utc::now().date_naive();
    let uploads = if user.last_reset != today {
        0
    } else {
        user.daily_uploads
    };
    let limit = if user.is_premium { 15 } else { 3 };
    Ok(Some(UserStatusResponse {
        is_premium: user.is_premium,
        daily_uploads: uploads,
        daily_upload_limit: limit,
        total_uploads: user.total_uploads,
    }))
}

pub async fn get_user_profile(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Option<UserProfileResponse>, sqlx::Error> {
    let user = get_user_by_id(pool, user_id).await?;
    let Some(user) = user else { return Ok(None) };
    let today = chrono::Utc::now().date_naive();
    let daily_uploads = if user.last_reset != today {
        0
    } else {
        user.daily_uploads
    };
    Ok(Some(UserProfileResponse {
        id: user.id,
        email: user.email,
        username: user.username,
        is_premium: user.is_premium,
        premium_expires_at: user.premium_expires_at,
        daily_uploads,
        daily_upload_limit: if user.is_premium { 15 } else { 3 },
        total_uploads: user.total_uploads,
        last_active: user.last_active,
        created_at: user.created_at,
    }))
}

pub async fn update_user_profile(
    pool: &PgPool,
    user_id: Uuid,
    email: &str,
    username: &str,
) -> Result<Option<User>, sqlx::Error> {
    let duplicate: Option<(i64,)> = sqlx::query_as(
        r#"SELECT 1
           FROM users
           WHERE id <> $1
             AND (email = $2 OR username = $3 OR email = $3 OR username = $2)
           LIMIT 1"#,
    )
    .bind(user_id)
    .bind(email)
    .bind(username)
    .fetch_optional(pool)
    .await?;
    if duplicate.is_some() {
        return Ok(None);
    }

    sqlx::query_as::<_, User>(
        r#"UPDATE users
           SET email = $2, username = $3, last_active = NOW()
           WHERE id = $1
           RETURNING id, email, username, password_hash, is_premium, premium_expires_at,
                     daily_uploads, total_uploads, last_reset, last_active, created_at"#,
    )
    .bind(user_id)
    .bind(email)
    .bind(username)
    .fetch_optional(pool)
    .await
}

pub async fn update_user_password(
    pool: &PgPool,
    user_id: Uuid,
    password_hash: &str,
) -> Result<bool, sqlx::Error> {
    let result =
        sqlx::query("UPDATE users SET password_hash = $2, last_active = NOW() WHERE id = $1")
            .bind(user_id)
            .bind(password_hash)
            .execute(pool)
            .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn delete_user_data(pool: &PgPool, user_id: Uuid) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM usage_events WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    if result.rows_affected() == 0 {
        tx.rollback().await?;
        return Ok(false);
    }
    tx.commit().await?;
    Ok(true)
}

pub async fn count_user_messages(pool: &PgPool, user_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(jsonb_array_length(messages)), 0)::BIGINT FROM chat_history WHERE user_id = $1",
    )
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
    sqlx::query(
        "INSERT INTO user_memories (user_id, fact, category, embedding) VALUES ($1, $2, $3, $4)",
    )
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
        let messages_json =
            serde_json::to_value(messages).unwrap_or(serde_json::Value::Array(vec![]));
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
    sqlx::query(
        "INSERT INTO usage_events (user_id, event, meta) VALUES ($1, 'guest_history_migrated', $2)",
    )
    .bind(user_id)
    .bind(serde_json::json!({"guest_id": guest_id, "messages": messages.len()}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(messages.len())
}

pub async fn update_user_premium(
    pool: &PgPool,
    user_id: Uuid,
    expires: chrono::DateTime<chrono::Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET is_premium = true, premium_expires_at = $2 WHERE id = $1")
        .bind(user_id)
        .bind(expires)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_admin_stats(pool: &PgPool) -> Result<AdminStatsResponse, sqlx::Error> {
    let total_users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await?;
    let total_premium: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE is_premium")
        .fetch_one(pool)
        .await?;
    let messages_today: i64 = sqlx::query_scalar(
        r#"SELECT COALESCE(SUM(jsonb_array_length(messages)), 0)::BIGINT
           FROM chat_history
           WHERE (created_at AT TIME ZONE 'UTC')::date = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date"#,
    ).fetch_one(pool).await?;
    let total_messages: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(jsonb_array_length(messages)), 0)::BIGINT FROM chat_history",
    )
    .fetch_one(pool)
    .await?;
    let uploads_today: i64 = sqlx::query_scalar(
        r#"SELECT COALESCE(SUM(daily_uploads), 0)::BIGINT
           FROM users
           WHERE last_reset = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date"#,
    )
    .fetch_one(pool)
    .await?;
    let total_uploads: i64 =
        sqlx::query_scalar("SELECT COALESCE(SUM(total_uploads), 0)::BIGINT FROM users")
            .fetch_one(pool)
            .await?;
    let active_guest_sessions: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM guest_sessions WHERE message_count > 0")
            .fetch_one(pool)
            .await?;
    let events_today: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM usage_events
           WHERE (created_at AT TIME ZONE 'UTC')::date = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date"#,
    ).fetch_one(pool).await?;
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

pub async fn search_admin_users(
    pool: &PgPool,
    search: &str,
    limit: i64,
    offset: i64,
) -> Result<Vec<AdminUserRow>, sqlx::Error> {
    sqlx::query_as::<_, AdminUserRow>(
        r#"SELECT id, email, username, is_premium, premium_expires_at, daily_uploads, total_uploads,
                  last_reset, last_active, created_at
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

pub async fn get_admin_user_detail(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Option<AdminUserDetailResponse>, sqlx::Error> {
    let user = sqlx::query_as::<_, AdminUserRow>(
        r#"SELECT id, email, username, is_premium, premium_expires_at, daily_uploads, total_uploads,
                  last_reset, last_active, created_at
           FROM users WHERE id = $1"#,
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    let Some(user) = user else { return Ok(None) };
    let message_count: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(jsonb_array_length(messages)), 0)::BIGINT FROM chat_history WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    let memory_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM user_memories WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await?;
    let conversations = sqlx::query_as::<_, AdminConversation>(
        r#"SELECT id, title, is_pinned, created_at, updated_at, messages
           FROM chat_history
           WHERE user_id = $1
           ORDER BY is_pinned DESC, updated_at DESC, id"#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let memories = sqlx::query_as::<_, AdminMemoryRow>(
        r#"SELECT fact, category, created_at
           FROM user_memories
           WHERE user_id = $1
           ORDER BY created_at DESC, id"#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let recent_events = sqlx::query_as::<_, AdminEventRow>(
        r#"SELECT id, user_id, guest_id, event, meta, created_at FROM usage_events
           WHERE user_id = $1 ORDER BY created_at DESC NULLS LAST LIMIT 100"#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(Some(AdminUserDetailResponse {
        user,
        message_count,
        memory_count,
        conversations,
        memories,
        recent_events,
    }))
}

pub async fn admin_drilldown(
    pool: &PgPool,
    metric: &str,
    limit: i64,
    offset: i64,
) -> Result<AdminDrilldownResponse, sqlx::Error> {
    match metric {
        "total-users" => {
            let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
                .fetch_one(pool)
                .await?;
            let rows = sqlx::query_scalar::<_, serde_json::Value>(
                r#"SELECT jsonb_build_object(
                           'id', id,
                           'email', email,
                           'username', username,
                           'premium', is_premium,
                           'registered', created_at
                       )
                   FROM users
                   ORDER BY created_at DESC NULLS LAST, id
                   LIMIT $1 OFFSET $2"#,
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            Ok(AdminDrilldownResponse {
                metric: metric.to_string(),
                title: "Total users".to_string(),
                description: "Every registered account, newest first.".to_string(),
                total,
                limit,
                offset,
                items: rows,
            })
        }
        "total-premium" => {
            let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE is_premium")
                .fetch_one(pool)
                .await?;
            let rows = sqlx::query_scalar::<_, serde_json::Value>(
                r#"SELECT jsonb_build_object(
                           'id', id,
                           'email', email,
                           'username', username,
                           'premium_expires_at', premium_expires_at
                       )
                   FROM users
                   WHERE is_premium
                   ORDER BY premium_expires_at DESC NULLS LAST, id
                   LIMIT $1 OFFSET $2"#,
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            Ok(AdminDrilldownResponse {
                metric: metric.to_string(),
                title: "Premium users".to_string(),
                description: "Accounts with an active premium subscription.".to_string(),
                total,
                limit,
                offset,
                items: rows,
            })
        }
        "messages-today" | "total-messages" => {
            let today = metric == "messages-today";
            let where_clause = if today {
                "WHERE (created_at AT TIME ZONE 'UTC')::date = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date"
            } else {
                ""
            };
            let total: i64 = sqlx::query_scalar(&format!(
                "SELECT COALESCE(SUM(jsonb_array_length(messages)), 0)::BIGINT FROM chat_history {}",
                where_clause
            ))
            .fetch_one(pool)
            .await?;
            let rows = sqlx::query_scalar::<_, serde_json::Value>(&format!(
                r#"SELECT jsonb_build_object(
                           'conversation_id', c.id,
                           'title', c.title,
                           'user_id', c.user_id,
                           'email', u.email,
                           'username', u.username,
                           'role', m.value ->> 'role',
                           'content', LEFT(m.value ->> 'content', 280),
                           'created_at', COALESCE((m.value ->> 'created_at')::timestamptz, c.created_at)
                       )
                   FROM chat_history c
                   JOIN users u ON u.id = c.user_id
                   CROSS JOIN LATERAL jsonb_array_elements(c.messages) WITH ORDINALITY AS m(value, ordinality)
                   {}
                   ORDER BY COALESCE((m.value ->> 'created_at')::timestamptz, c.created_at) DESC, c.id, m.ordinality
                   LIMIT $1 OFFSET $2"#,
                where_clause
            ))
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            Ok(AdminDrilldownResponse {
                metric: metric.to_string(),
                title: if today {
                    "Messages today".to_string()
                } else {
                    "Total messages".to_string()
                },
                description: if today {
                    "Individual user and assistant messages created in the current UTC day."
                        .to_string()
                } else {
                    "Every individual user and assistant message stored across all conversations."
                        .to_string()
                },
                total,
                limit,
                offset,
                items: rows,
            })
        }
        "uploads-today" | "total-uploads" => {
            let today = metric == "uploads-today";
            let (total, rows) = if today {
                let total: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(daily_uploads), 0)::BIGINT FROM users WHERE last_reset = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date",
                )
                .fetch_one(pool)
                .await?;
                let rows = sqlx::query_scalar::<_, serde_json::Value>(
                    r#"SELECT jsonb_build_object(
                               'id', id,
                               'email', email,
                               'username', username,
                               'uploads', daily_uploads,
                               'last_reset', last_reset
                           )
                       FROM users
                       WHERE daily_uploads > 0
                         AND last_reset = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date
                       ORDER BY daily_uploads DESC, id
                       LIMIT $1 OFFSET $2"#,
                )
                .bind(limit)
                .bind(offset)
                .fetch_all(pool)
                .await?;
                (total, rows)
            } else {
                let total: i64 =
                    sqlx::query_scalar("SELECT COALESCE(SUM(total_uploads), 0)::BIGINT FROM users")
                        .fetch_one(pool)
                        .await?;
                let rows = sqlx::query_scalar::<_, serde_json::Value>(
                    r#"SELECT jsonb_build_object(
                               'id', id,
                               'email', email,
                               'username', username,
                               'uploads', total_uploads
                           )
                       FROM users
                       WHERE total_uploads > 0
                       ORDER BY total_uploads DESC, id
                       LIMIT $1 OFFSET $2"#,
                )
                .bind(limit)
                .bind(offset)
                .fetch_all(pool)
                .await?;
                (total, rows)
            };
            Ok(AdminDrilldownResponse {
                metric: metric.to_string(),
                title: if today {
                    "Uploads today".to_string()
                } else {
                    "Total uploads".to_string()
                },
                description: if today {
                    "Image uploads contributed by each user for the current UTC day; daily counters reset at midnight UTC.".to_string()
                } else {
                    "Lifetime image uploads contributed by each user.".to_string()
                },
                total,
                limit,
                offset,
                items: rows,
            })
        }
        "active-guests" => {
            let total: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM guest_sessions WHERE message_count > 0")
                    .fetch_one(pool)
                    .await?;
            let rows = sqlx::query_scalar::<_, serde_json::Value>(
                r#"SELECT jsonb_build_object(
                           'id', id,
                           'device_id', device_id,
                           'message_count', message_count,
                           'created_at', created_at
                       )
                   FROM guest_sessions
                   WHERE message_count > 0
                   ORDER BY message_count DESC, created_at DESC, id
                   LIMIT $1 OFFSET $2"#,
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            Ok(AdminDrilldownResponse {
                metric: metric.to_string(),
                title: "Active guests".to_string(),
                description: "Guest sessions with at least one message, ordered by message count."
                    .to_string(),
                total,
                limit,
                offset,
                items: rows,
            })
        }
        "events-today" => {
            let total: i64 = sqlx::query_scalar(
                r#"SELECT COUNT(*) FROM usage_events
                   WHERE (created_at AT TIME ZONE 'UTC')::date = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date"#,
            )
            .fetch_one(pool)
            .await?;
            let rows = sqlx::query_scalar::<_, serde_json::Value>(
                r#"SELECT jsonb_build_object(
                           'id', id,
                           'event', event,
                           'user_id', user_id,
                           'guest_id', guest_id,
                           'meta', meta,
                           'created_at', created_at
                       )
                   FROM usage_events
                   WHERE (created_at AT TIME ZONE 'UTC')::date = (CURRENT_TIMESTAMP AT TIME ZONE 'UTC')::date
                   ORDER BY created_at DESC NULLS LAST, id
                   LIMIT $1 OFFSET $2"#,
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            Ok(AdminDrilldownResponse {
                metric: metric.to_string(),
                title: "Events today".to_string(),
                description: "Usage events recorded during the current UTC day.".to_string(),
                total,
                limit,
                offset,
                items: rows,
            })
        }
        _ => Err(sqlx::Error::Decode(Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Unknown metric '{}'", metric),
        )))),
    }
}

pub async fn search_admin_events(
    pool: &PgPool,
    event: Option<String>,
    user_id: Option<Uuid>,
    from: Option<chrono::DateTime<chrono::Utc>>,
    to: Option<chrono::DateTime<chrono::Utc>>,
    limit: i64,
    offset: i64,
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
    qb.push(" ORDER BY created_at DESC NULLS LAST LIMIT ")
        .push_bind(limit);
    qb.push(" OFFSET ").push_bind(offset);
    qb.build_query_as::<AdminEventRow>().fetch_all(pool).await
}
