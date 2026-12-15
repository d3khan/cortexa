use crate::models::*;
use sqlx::postgres::PgPool;
use uuid::Uuid;

pub async fn create_user(
    pool: &PgPool,
    email: &str,
    password_hash: &str,
) -> Result<User, sqlx::Error> {
    let row = sqlx::query_as::<_, User>(
        r#"INSERT INTO users (email, password_hash) VALUES ($1, $2)
           RETURNING id, email, password_hash, is_premium, daily_uploads, last_reset, created_at"#,
    )
    .bind(email)
    .bind(password_hash)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

pub async fn get_user_by_email(
    pool: &PgPool,
    email: &str,
) -> Result<Option<User>, sqlx::Error> {
    let row = sqlx::query_as::<_, User>(
        r#"SELECT id, email, password_hash, is_premium, daily_uploads, last_reset, created_at
           FROM users WHERE email = $1"#,
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn get_user_by_id(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Option<User>, sqlx::Error> {
    let row = sqlx::query_as::<_, User>(
        r#"SELECT id, email, password_hash, is_premium, daily_uploads, last_reset, created_at
           FROM users WHERE id = $1"#,
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn check_and_increment_upload(
    pool: &PgPool,
    user_id: Uuid,
    _is_premium: bool,
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let user: Option<User> = sqlx::query_as(
        r#"SELECT id, email, password_hash, is_premium, daily_uploads, last_reset, created_at
           FROM users WHERE id = $1 FOR UPDATE"#,
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    let user = match user {
        Some(u) => u,
        None => {
            tx.rollback().await?;
            return Ok(false);
        }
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
        return Ok(false);
    }

    sqlx::query(
        r#"UPDATE users SET daily_uploads = daily_uploads + 1, last_reset = $2 WHERE id = $1"#,
    )
    .bind(user_id)
    .bind(today)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(true)
}

pub async fn save_chat_history(
    pool: &PgPool,
    user_id: Uuid,
    messages: &serde_json::Value,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query_as::<_, (Uuid,)>(
        r#"INSERT INTO chat_history (user_id, messages) VALUES ($1, $2)
           RETURNING id"#,
    )
    .bind(user_id)
    .bind(messages)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

pub async fn migrate_guest_history(
    pool: &PgPool,
    user_id: Uuid,
    messages: &[crate::models::ChatMessage],
) -> Result<usize, sqlx::Error> {
    let messages_json = serde_json::to_value(messages).unwrap_or(serde_json::Value::Array(vec![]));
    let row = sqlx::query_as::<_, (Uuid,)>(
        r#"INSERT INTO chat_history (user_id, messages) VALUES ($1, $2)
           RETURNING id"#,
    )
    .bind(user_id)
    .bind(messages_json)
    .fetch_one(pool)
    .await?;
    let _ = row;
    Ok(messages.len())
}

pub async fn search_memories(
    pool: &PgPool,
    user_id: Uuid,
    embedding: &[f32],
) -> Result<Vec<MemorySummary>, sqlx::Error> {
    let rows = sqlx::query_as::<_, MemorySummary>(
        r#"SELECT fact, category FROM user_memories
           WHERE user_id = $1 AND embedding IS NOT NULL
           ORDER BY embedding <=> $2::vector
           LIMIT 3"#,
    )
    .bind(user_id)
    .bind(embedding)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

#[allow(dead_code)]
pub async fn insert_memory(
    pool: &PgPool,
    user_id: Uuid,
    fact: &str,
    category: Option<&str>,
    embedding: &[f32],
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"INSERT INTO user_memories (user_id, fact, category, embedding)
           VALUES ($1, $2, $3, $4::vector)"#,
    )
    .bind(user_id)
    .bind(fact)
    .bind(category)
    .bind(embedding)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn update_user_premium(
    pool: &PgPool,
    user_id: Uuid,
    is_premium: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET is_premium = $2 WHERE id = $1")
        .bind(user_id)
        .bind(is_premium)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_user_status(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Option<UserStatusResponse>, sqlx::Error> {
    let user = get_user_by_id(pool, user_id).await?;
    let user = match user {
        Some(u) => u,
        None => return Ok(None),
    };

    let today = chrono::Utc::now().date_naive();
    let uploads = if user.last_reset != today { 0 } else { user.daily_uploads };
    let limit = if user.is_premium { 15 } else { 3 };

    Ok(Some(UserStatusResponse {
        is_premium: user.is_premium,
        daily_uploads: uploads,
        daily_upload_limit: limit,
    }))
}

pub async fn get_admin_stats(
    pool: &PgPool,
) -> Result<AdminStatsResponse, sqlx::Error> {
    let total_users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await?;

    let total_premium: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE is_premium = true")
        .fetch_one(pool)
        .await?;

    let total_messages: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_history")
        .fetch_one(pool)
        .await?;

    let total_images: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_history WHERE messages::text LIKE '%image%'")
        .fetch_one(pool)
        .await?;

    Ok(AdminStatsResponse {
        total_users,
        total_premium,
        total_messages,
        total_image_uploads: total_images,
    })
}

pub async fn search_admin_users(
    pool: &PgPool,
    search: &str,
) -> Result<Vec<AdminUserResponse>, sqlx::Error> {
    let rows = sqlx::query_as::<_, AdminUserResponse>(
        r#"SELECT email, is_premium, daily_uploads, created_at FROM users
           WHERE email ILIKE $1
           ORDER BY created_at DESC"#,
    )
    .bind(format!("%{}%", search))
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
