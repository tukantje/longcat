use axum::{
    routing::{get, post},
    Router,
};
use sqlx::SqlitePool;
use std::net::SocketAddr;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod db;
mod git_storage;
mod handlers;

use git_storage::GitStorage;

#[derive(Clone)]
pub struct AppState {
    db: SqlitePool,
    git_store: GitStorage,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "server=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let db_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://data/longcat.db".into());
    let pool = db::init_db(&db_url).await?;

    let git_store = GitStorage::new("data/content")?;

    let state = AppState {
        db: pool,
        git_store,
    };

    let app = Router::new()
        .route("/posts", post(handlers::create_post).get(handlers::list_posts))
        .route("/posts/:id", get(handlers::get_post))
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));
    tracing::info!("listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
