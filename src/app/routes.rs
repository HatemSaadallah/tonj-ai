use crate::app::error::{ApiJson, AppError};
use crate::app::identity::ensure_identity;
use crate::app::match_manager::match_metadata;
use crate::app::rate_limit::Endpoint;
use crate::app::state::{AppState, CreateMatchRequest, JoinMatchRequest, MatchMetadata, UserId};
use crate::app::{auth, oauth, profile, ranked};
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{middleware, Extension, Json, Router};
use serde_json::json;
use std::net::SocketAddr;
use std::time::Duration;

/// Longest a health check waits for MongoDB before reporting it unreachable.
const HEALTH_PING_TIMEOUT: Duration = Duration::from_secs(2);

pub fn router(state: AppState) -> Router<AppState> {
    let identified = || middleware::from_fn_with_state(state.clone(), ensure_identity);
    Router::new()
        .route("/favicon.ico", get(|| async { StatusCode::NO_CONTENT }))
        // Old links that used to create or join matches on GET; they no longer change anything.
        .route("/play", get(|| async { Redirect::to("/") }))
        .route("/join", get(|| async { Redirect::to("/") }))
        .route("/api/guest", get(auth::guest))
        .route("/api/auth/register", post(auth::register))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/me", get(auth::me))
        .route("/api/auth/providers", get(auth_providers))
        .route("/api/auth/google", get(oauth::google_redirect))
        .route("/api/auth/google/callback", get(oauth::google_callback))
        .route("/api/profile/theme", post(profile::save_theme))
        .route("/api/matches", post(create_match).route_layer(identified()))
        .route(
            "/api/matches/join",
            post(join_match).route_layer(identified()),
        )
        .route("/api/matches/:id", get(get_match).route_layer(identified()))
        .route(
            "/api/matchmaking/join",
            post(ranked::join_queue).route_layer(identified()),
        )
        .route(
            "/api/matchmaking/status",
            get(ranked::queue_status).route_layer(identified()),
        )
        .route(
            "/api/matchmaking/leave",
            post(ranked::leave_queue).route_layer(identified()),
        )
        .route(
            "/api/leaderboard",
            get(ranked::leaderboard).route_layer(identified()),
        )
}

pub async fn healthz(State(state): State<AppState>) -> Response {
    let ping = tokio::time::timeout(HEALTH_PING_TIMEOUT, state.db.ping()).await;
    match ping {
        Ok(Ok(())) => Json(json!({ "status": "ok" })).into_response(),
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "health check: MongoDB ping failed");
            unavailable()
        }
        Err(_) => {
            tracing::warn!("health check: MongoDB ping timed out");
            unavailable()
        }
    }
}

fn unavailable() -> Response {
    let body = Json(json!({ "status": "unavailable", "error": "database unreachable" }));
    (StatusCode::SERVICE_UNAVAILABLE, body).into_response()
}

async fn auth_providers(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({ "google": state.config.google_client().is_some() }))
}

async fn create_match(
    State(state): State<AppState>,
    Extension(UserId(user_id)): Extension<UserId>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    ApiJson(payload): ApiJson<CreateMatchRequest>,
) -> Result<Json<MatchMetadata>, AppError> {
    auth::check_rate_limit(&state, Endpoint::CreateMatch, &headers, peer).await?;
    let match_doc = state
        .matches
        .create_match(user_id, payload.mode, payload.difficulty)
        .await?;
    Ok(Json(match_metadata(match_doc, 0)))
}

async fn join_match(
    State(state): State<AppState>,
    Extension(UserId(user_id)): Extension<UserId>,
    ApiJson(payload): ApiJson<JoinMatchRequest>,
) -> Result<Json<MatchMetadata>, AppError> {
    let invite_code = payload.invite_code.trim();
    if invite_code.is_empty() {
        return Err(AppError::BadRequest("invite code is required".to_string()));
    }
    let match_doc = state
        .matches
        .join_match(user_id.clone(), invite_code)
        .await?;
    let seat = match_doc
        .seat_of(&user_id)
        .ok_or_else(|| AppError::internal("joined match does not list the joining player"))?;
    Ok(Json(match_metadata(match_doc, seat)))
}

async fn get_match(
    State(state): State<AppState>,
    Path(match_id): Path<String>,
    Extension(UserId(user_id)): Extension<UserId>,
) -> Result<Json<MatchMetadata>, AppError> {
    Ok(Json(state.matches.get_match(&match_id, &user_id).await?))
}
