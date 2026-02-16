use tonj::{app, infra};
use axum::{routing::get, Router};
use std::path::Path;
use http::header::HeaderValue;
use std::net::SocketAddr;
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use tokio::signal;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let config = app::state::AppConfig::from_env()?;
    let db = infra::db::MongoRepo::connect(&config).await?;
    let match_manager = app::match_manager::MatchManager::new(db.clone());
    let app_state = app::state::AppState::new(config.clone(), db, match_manager);

    let api = app::routes::router(app_state.clone());
    let ws_router = app::ws::router();

    let static_dir = Path::new("frontend/dist");
    let spa = ServeDir::new(static_dir)
        .not_found_service(ServeFile::new(static_dir.join("index.html")));

    let app = Router::new()
        .merge(api)
        .merge(ws_router)
        .route("/healthz", get(app::routes::healthz))
        .fallback_service(spa)
        .with_state(app_state)
        .layer(TraceLayer::new_for_http())
        .layer(
            CorsLayer::new()
                .allow_origin([
                    HeaderValue::from_static("http://localhost:3000"),
                    HeaderValue::from_static("http://localhost:3001"),
                    HeaderValue::from_static("http://localhost:3002"),
                    HeaderValue::from_static("http://127.0.0.1:3000"),
                    HeaderValue::from_static("http://127.0.0.1:3001"),
                    HeaderValue::from_static("http://127.0.0.1:3002"),
                ])
                .allow_credentials(true)
                .allow_methods([http::Method::GET, http::Method::POST, http::Method::OPTIONS])
                .allow_headers([
                    http::header::CONTENT_TYPE,
                    http::header::ACCEPT,
                    http::header::ORIGIN,
                ]),
        );

    let addr: SocketAddr = config.bind_addr.parse()?;
    tracing::info!("listening on {}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app.into_make_service())
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
