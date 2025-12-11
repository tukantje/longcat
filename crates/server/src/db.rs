use sqlx::sqlite::{SqlitePool, SqlitePoolOptions};
use anyhow::Result;
use std::path::Path;

pub async fn init_db(db_url: &str) -> Result<SqlitePool> {
    // Create the db file if it doesn't exist (sqlx requires the file to exist for sqlite)
    if !db_url.contains(":memory:") {
        let path = db_url.trim_start_matches("sqlite://");
        if !Path::new(path).exists() {
            std::fs::File::create(path)?;
        }
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(db_url)
        .await?;

    // Run migrations
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await?;

    Ok(pool)
}
