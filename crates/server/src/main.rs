mod api;
mod config;
mod error;
mod store;

use anyhow::{Context, Result};
use axum::{Router, http::Method, routing::get};
use config::Config;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

#[derive(Clone)]
pub struct AppState {
    pub pool: sqlx::PgPool,
    pub config: Arc<Config>,
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=info".into()),
        )
        .init();

    let config = Arc::new(Config::from_env()?);
    let pool = PgPoolOptions::new()
        .max_connections(20)
        .connect(&config.database_url)
        .await
        .context("failed to connect to PostgreSQL")?;
    sqlx::migrate!()
        .run(&pool)
        .await
        .context("failed to apply database migrations")?;
    tokio::fs::create_dir_all(&config.artifact_dir)
        .await
        .context("failed to create artifact directory")?;

    let state = AppState {
        pool: pool.clone(),
        config: config.clone(),
    };
    tokio::spawn(store::orphan_stale_executions(pool));

    let app = Router::new()
        .route("/health", get(api::health))
        .merge(api::console_routes(state.clone()))
        .merge(api::worker_routes(state.clone()))
        .layer(TraceLayer::new_for_http())
        .layer(
            CorsLayer::new()
                .allow_origin(tower_http::cors::Any)
                .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
                .allow_headers(tower_http::cors::Any),
        )
        .with_state(state)
        .fallback_service(
            ServeDir::new(&config.web_dist)
                .fallback(ServeFile::new(config.web_dist.join("index.html"))),
        );

    let listener = tokio::net::TcpListener::bind(config.bind_addr).await?;
    tracing::info!(address = %config.bind_addr, "Archon Team server listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
