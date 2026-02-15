use crate::app::state::{AppState, AuthRequest, UserId};
use crate::infra::db::{parse_session_cookie, session_cookie_value};
use argon2::{password_hash::SaltString, Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::Utc;
use rand::thread_rng;
use serde_json::json;

pub async fn register(
    State(state): State<AppState>,
    Json(payload): Json<AuthRequest>,
) -> Result<Response, StatusCode> {
    let mut limiter = state.rate_limiter.write().await;
    if !limiter.allow("register".to_string()) {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    drop(limiter);

    if payload.email.trim().is_empty() || payload.password.len() < 8 {
        return Err(StatusCode::BAD_REQUEST);
    }

    if state
        .db
        .find_user_by_email(&payload.email)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .is_some()
    {
        return Err(StatusCode::CONFLICT);
    }

    let salt = SaltString::generate(&mut thread_rng());
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(payload.password.as_bytes(), &salt)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .to_string();

    let user = state
        .db
        .create_user(&payload.email, &hash)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let session = state
        .db
        .create_session(user._id.clone())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut jar = CookieJar::new();
    let cookie = build_session_cookie(&state, &session._id);
    jar = jar.add(cookie);

    Ok((jar, Json(json!({ "id": user._id, "email": user.email }))).into_response())
}

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<AuthRequest>,
) -> Result<Response, StatusCode> {
    let mut limiter = state.rate_limiter.write().await;
    if !limiter.allow("login".to_string()) {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    drop(limiter);

    let Some(user) = state
        .db
        .find_user_by_email(&payload.email)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    else {
        return Err(StatusCode::UNAUTHORIZED);
    };

    let parsed = PasswordHash::new(&user.password_hash)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if Argon2::default()
        .verify_password(payload.password.as_bytes(), &parsed)
        .is_err()
    {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let session = state
        .db
        .create_session(user._id.clone())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let mut jar = CookieJar::new();
    let cookie = build_session_cookie(&state, &session._id);
    jar = jar.add(cookie);

    Ok((jar, Json(json!({ "id": user._id, "email": user.email }))).into_response())
}

pub async fn logout(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<Response, StatusCode> {
    if let Some(cookie) = jar.get("tonj_session") {
        if let Some(session_id) = parse_session_cookie(cookie.value()) {
            let _ = state.db.delete_session(&session_id).await;
        }
    }
    let jar = jar.remove(Cookie::from("tonj_session"));
    Ok((jar, StatusCode::NO_CONTENT).into_response())
}

pub async fn me(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<Response, StatusCode> {
    let Some(session_id) = jar
        .get("tonj_session")
        .and_then(|cookie| parse_session_cookie(cookie.value()))
    else {
        return Err(StatusCode::UNAUTHORIZED);
    };

    let Some(session) = state
        .db
        .get_session(&session_id)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    else {
        return Err(StatusCode::UNAUTHORIZED);
    };

    if session.expires_at < Utc::now() {
        return Err(StatusCode::UNAUTHORIZED);
    }

    Ok(Json(json!({ "user_id": session.user_id })).into_response())
}

pub async fn ensure_guest(
    State(_state): State<AppState>,
    jar: CookieJar,
    mut req: Request,
    next: axum::middleware::Next,
) -> Result<Response, StatusCode> {
    let guest_id = jar
        .get("tonj_guest")
        .map(|cookie| cookie.value().to_string())
        .or_else(|| {
            req.headers()
                .get("x-guest-id")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    req.headers_mut().insert(
        header::HeaderName::from_static("x-user-id"),
        HeaderValue::from_str(&guest_id).unwrap(),
    );
    req.extensions_mut().insert(UserId(guest_id));
    Ok(next.run(req).await)
}

fn build_session_cookie(state: &AppState, session_id: &str) -> Cookie<'static> {
    let mut cookie = Cookie::new("tonj_session", session_cookie_value(session_id));
    cookie.set_http_only(true);
    cookie.set_secure(state.config.cookie_secure);
    cookie.set_same_site(SameSite::Lax);
    cookie.set_path("/");
    cookie
}

pub fn build_guest_cookie(state: &AppState, guest_id: String) -> Cookie<'static> {
    let mut cookie = Cookie::new("tonj_guest", guest_id);
    cookie.set_http_only(true);
    cookie.set_secure(state.config.cookie_secure);
    cookie.set_same_site(SameSite::Lax);
    cookie.set_path("/");
    cookie
}

impl crate::app::state::RateLimiter {
    pub fn allow(&mut self, key: String) -> bool {
        let now = Utc::now();
        let bucket = self.buckets.entry(key).or_insert(crate::app::state::TokenBucket {
            tokens: self.capacity,
            last_refill: now,
        });
        let elapsed = (now - bucket.last_refill).num_seconds().max(0) as f64;
        let refill = elapsed * self.refill_per_second;
        bucket.tokens = (bucket.tokens + refill).min(self.capacity);
        bucket.last_refill = now;
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}
