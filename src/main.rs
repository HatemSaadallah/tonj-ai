mod ai;
mod app;
mod domain;
mod infra;
mod ui;

use axum::{routing::get, Router};
use leptos::LeptosOptions;
use leptos_axum::{generate_route_list, LeptosRoutes};
use app::state::AppConfig;
use std::net::SocketAddr;
use tokio::signal;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let config = AppConfig::from_env()?;
    let db = infra::db::MongoRepo::connect(&config).await?;
    let match_manager = app::match_manager::MatchManager::new(db.clone());

    let leptos_options = LeptosOptions {
        site_addr: config.bind_addr.parse().unwrap(),
        ..Default::default()
    };
    let routes = generate_route_list(ui::leptos_ui::App);

    let app_state = app::state::AppState::new(config.clone(), db, match_manager, leptos_options);

    let api = app::routes::router(app_state.clone());
    let ws_router = app::ws::router();

    let app = Router::new()
        .merge(api)
        .merge(ws_router)
        .leptos_routes(
            &app_state,
            routes,
            ui::leptos_ui::App,
        )
        .route("/healthz", get(app::routes::healthz))
        .with_state(app_state)
        .layer(TraceLayer::new_for_http())
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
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
