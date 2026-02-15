use crate::auth;
use crate::models::{AppState, CreateMatchRequest, JoinMatchRequest, MatchMetadata};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{middleware, response::IntoResponse, Json, Router};
use serde_json::json;
use uuid::Uuid;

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
        .and_then(|v| Uuid::parse_str(&v).ok())
        .unwrap_or_else(Uuid::new_v4);
    let jar = jar.add(auth::build_guest_cookie(&state, guest_id));
    Ok((jar, Json(json!({ "guest_id": guest_id }))).into_response())
}

async fn create_match(
    State(state): State<AppState>,
    Json(payload): Json<CreateMatchRequest>,
    req: axum::http::Request<axum::body::Body>,
) -> Result<Json<MatchMetadata>, StatusCode> {
    let user_id = user_id_from_req(&req)?;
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
    Json(payload): Json<JoinMatchRequest>,
    req: axum::http::Request<axum::body::Body>,
) -> Result<Json<MatchMetadata>, StatusCode> {
    let user_id = user_id_from_req(&req)?;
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
    Path(match_id): Path<Uuid>,
    req: axum::http::Request<axum::body::Body>,
) -> Result<Json<MatchMetadata>, StatusCode> {
    let _user_id = user_id_from_req(&req)?;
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

fn user_id_from_req(req: &axum::http::Request<axum::body::Body>) -> Result<Uuid, StatusCode> {
    let user_id = req
        .headers()
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(user_id)
}
