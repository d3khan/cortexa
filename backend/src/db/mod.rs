pub mod queries;

pub async fn create_pool(database_url: &str) -> Result<sqlx::Pool<sqlx::Postgres>, sqlx::Error> {
    let pool = sqlx::postgres::PgPool::connect(database_url).await?;
    Ok(pool)
}

pub async fn run_migrations(pool: &sqlx::Pool<sqlx::Postgres>) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("./migrations").run(pool).await
}

pub type DbPool = sqlx::Pool<sqlx::Postgres>;
