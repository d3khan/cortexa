pub mod queries;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::ConnectOptions;
use std::str::FromStr;
use std::time::Duration;

pub async fn create_pool(database_url: &str) -> Result<sqlx::Pool<sqlx::Postgres>, sqlx::Error> {
    let options = PgConnectOptions::from_str(database_url)?
        .log_slow_statements(tracing::log::LevelFilter::Warn, Duration::from_secs(5));
    let pool = PgPoolOptions::new()
        .test_before_acquire(true)
        .max_lifetime(Duration::from_secs(300))
        .idle_timeout(Duration::from_secs(60))
        .connect_with(options)
        .await?;
    Ok(pool)
}

pub async fn run_migrations(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("./migrations").run(pool).await
}

pub type DbPool = sqlx::Pool<sqlx::Postgres>;
