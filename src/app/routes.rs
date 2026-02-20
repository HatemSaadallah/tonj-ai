use crate::app::auth;
use crate::app::state::{AppState, CreateMatchRequest, JoinMatchRequest, MatchMetadata, UserId};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{middleware, response::IntoResponse, Json, Router};
use axum::response::Redirect;
use serde_json::json;

pub fn router(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/favicon.ico", get(|| async { axum::http::StatusCode::NO_CONTENT }))
        .route("/api/guest", get(guest))
        .route("/play", get(play_match))
        .route("/join", get(join_by_code))
        .route("/api/auth/register", post(auth::register))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/me", get(auth::me))
        .route("/api/auth/providers", get(auth_providers))
        .route("/api/auth/google", get(auth::google_redirect))
        .route("/api/auth/google/callback", get(auth::google_callback))
        .route(
            "/api/matches",
            post(create_match).route_layer(middleware::from_fn_with_state(
                state.clone(),
                auth::ensure_guest,
            )),
        )
        .route(
            "/api/matches/join",
            post(join_match).route_layer(middleware::from_fn_with_state(
                state.clone(),
                auth::ensure_guest,
            )),
        )
        .route(
            "/api/matches/:id",
            get(get_match).route_layer(middleware::from_fn_with_state(
                state,
                auth::ensure_guest,
            )),
        )
}

pub async fn healthz() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

async fn auth_providers(State(state): State<AppState>) -> Json<serde_json::Value> {
    let google = state.config.google_client_id.is_some()
        && state.config.google_client_secret.is_some();
    Json(json!({ "google": google }))
}

#[derive(serde::Deserialize)]
struct PlayQuery {
    mode: Option<String>,
    difficulty: Option<String>,
}

async fn play_match(
    State(state): State<AppState>,
    Query(query): Query<PlayQuery>,
    jar: axum_extra::extract::cookie::CookieJar,
) -> Result<axum::response::Response, StatusCode> {
    let guest_id = jar
        .get("tonj_guest")
        .map(|cookie| cookie.value().to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let jar = jar.add(auth::build_guest_cookie(&state, guest_id.clone()));
    let mode = query.mode.unwrap_or_else(|| "pvp".to_string());
    let match_doc = state
        .matches
        .create_match(guest_id, mode, query.difficulty)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((jar, Redirect::to(&format!("/match/{}", match_doc._id))).into_response())
}

#[derive(serde::Deserialize)]
struct JoinQuery {
    invite_code: String,
}

async fn join_by_code(
    State(state): State<AppState>,
    Query(query): Query<JoinQuery>,
    jar: axum_extra::extract::cookie::CookieJar,
) -> Result<axum::response::Response, StatusCode> {
    let guest_id = jar
        .get("tonj_guest")
        .map(|cookie| cookie.value().to_string())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let jar = jar.add(auth::build_guest_cookie(&state, guest_id.clone()));
    let match_doc = state
        .matches
        .join_match(guest_id, &query.invite_code)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((jar, Redirect::to(&format!("/match/{}", match_doc._id))).into_response())
}

#[derive(serde::Deserialize)]
struct GuestQuery {
    guest_id: Option<String>,
}

async fn guest(
    State(state): State<AppState>,
    Query(query): Query<GuestQuery>,
    jar: axum_extra::extract::cookie::CookieJar,
) -> Result<axum::response::Response, StatusCode> {
    // Preserve existing cookie; only generate a new ID if none exists
    let guest_id = jar
        .get("tonj_guest")
        .map(|cookie| cookie.value().to_string())
        .or(query.guest_id)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let jar = jar.add(auth::build_guest_cookie(&state, guest_id.clone()));
    Ok((jar, Json(json!({ "guest_id": guest_id }))).into_response())
}

async fn create_match(
    State(state): State<AppState>,
    axum::Extension(UserId(user_id)): axum::Extension<UserId>,
    Json(payload): Json<CreateMatchRequest>,
) -> Result<Json<MatchMetadata>, StatusCode> {
    let match_doc = state
        .matches
        .create_match(user_id, payload.mode, payload.difficulty)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(MatchMetadata {
        id: match_doc._id,
        status: match_doc.status,
        players: match_doc.players,
        invite_code: match_doc.invite_code,
        updated_at: match_doc.updated_at,
        winner: match_doc.winner,
        mode: match_doc.mode,
        ai_profile: match_doc.ai_profile,
    }))
}

async fn join_match(
    State(state): State<AppState>,
    axum::Extension(UserId(user_id)): axum::Extension<UserId>,
    Json(payload): Json<JoinMatchRequest>,
) -> Result<Json<MatchMetadata>, StatusCode> {
    let match_doc = state
        .matches
        .join_match(user_id, &payload.invite_code)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(MatchMetadata {
        id: match_doc._id,
        status: match_doc.status,
        players: match_doc.players,
        invite_code: match_doc.invite_code,
        updated_at: match_doc.updated_at,
        winner: match_doc.winner,
        mode: match_doc.mode,
        ai_profile: match_doc.ai_profile,
    }))
}

async fn get_match(
    State(state): State<AppState>,
    Path(match_id): Path<String>,
    axum::Extension(UserId(_user_id)): axum::Extension<UserId>,
) -> Result<Json<MatchMetadata>, StatusCode> {
    let match_doc = state
        .matches
        .get_match(match_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(MatchMetadata {
        id: match_doc._id,
        status: match_doc.status,
        players: match_doc.players,
        invite_code: match_doc.invite_code,
        updated_at: match_doc.updated_at,
        winner: match_doc.winner,
        mode: match_doc.mode,
        ai_profile: match_doc.ai_profile,
    }))
}
