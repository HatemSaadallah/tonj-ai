use crate::app::auth;
use crate::app::state::{AppState, CreateMatchRequest, JoinMatchRequest, MatchMetadata, UserId};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{middleware, response::IntoResponse, Json, Router};
use serde_json::json;

pub fn router(state: AppState) -> Router<AppState> {
    Router::new()
        .route("/api/guest", get(guest))
        .route("/api/auth/register", post(auth::register))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/me", get(auth::me))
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

#[derive(serde::Deserialize)]
struct GuestQuery {
    guest_id: Option<String>,
}

async fn guest(
    State(state): State<AppState>,
    Query(query): Query<GuestQuery>,
    jar: axum_extra::extract::cookie::CookieJar,
) -> Result<axum::response::Response, StatusCode> {
    let guest_id = query
        .guest_id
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
