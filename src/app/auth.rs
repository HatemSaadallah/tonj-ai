//! Email/password accounts, sessions and guest identities.

use crate::app::error::{ApiJson, AppError};
use crate::app::identity::{
    guest_theme, mint_guest, removal_cookie, resolve_identity, session_id, start_session,
    SESSION_COOKIE,
};
use crate::app::ranked::RatingSummary;
use crate::app::rate_limit::{client_ip, Endpoint};
use crate::app::state::{AppState, AuthRequest};
use crate::infra::models::{rating_display_name, PlayerRating, PlayerTheme};
use argon2::password_hash::{self, SaltString};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use axum_extra::extract::cookie::{CookieJar, PrivateCookieJar};
use rand::thread_rng;
use serde::Serialize;
use serde_json::json;
use std::net::SocketAddr;
use std::ops::RangeInclusive;

const PASSWORD_LENGTH: RangeInclusive<usize> = 8..=128;
/// RFC 5321 limit on a forward path.
const MAX_EMAIL_LENGTH: usize = 254;

/// `GET /api/auth/me` body.
#[derive(Debug, Serialize)]
struct MeBody {
    user_id: String,
    email: Option<String>,
    theme: PlayerTheme,
    #[serde(flatten)]
    rating: RatingSummary,
}

/// `GET /api/guest` body.
#[derive(Debug, Serialize)]
struct GuestBody {
    guest_id: String,
    authenticated: bool,
    email: Option<String>,
    theme: PlayerTheme,
    #[serde(flatten)]
    rating: RatingSummary,
}

/// Spend a rate-limit token for `endpoint` from the caller's IP.
pub async fn check_rate_limit(
    state: &AppState,
    endpoint: Endpoint,
    headers: &HeaderMap,
    peer: Option<ConnectInfo<SocketAddr>>,
) -> Result<(), AppError> {
    let ip = client_ip(headers, peer.map(|ConnectInfo(addr)| addr));
    let key = endpoint.key(ip.unwrap_or(std::net::Ipv4Addr::UNSPECIFIED.into()));
    let allowed = state.rate_limiter.lock().await.allow(&key);
    if allowed {
        Ok(())
    } else {
        Err(AppError::TooManyRequests)
    }
}

/// Trimmed, lowercased email with a non-empty local part and domain.
pub fn normalize_email(raw: &str) -> Result<String, AppError> {
    let invalid = || AppError::BadRequest("invalid email address".to_string());
    let email = raw.trim().to_lowercase();
    let (local, domain) = email.split_once('@').ok_or_else(invalid)?;
    let well_formed = !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && email.len() <= MAX_EMAIL_LENGTH
        && !email.chars().any(char::is_whitespace);
    if well_formed {
        Ok(email)
    } else {
        Err(invalid())
    }
}

pub fn validate_password(password: &str) -> Result<(), AppError> {
    if PASSWORD_LENGTH.contains(&password.chars().count()) {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!(
            "password must be {} to {} characters",
            PASSWORD_LENGTH.start(),
            PASSWORD_LENGTH.end()
        )))
    }
}

/// Argon2 is deliberately slow, so it runs on the blocking pool, not an async worker.
async fn hash_password(password: String) -> Result<String, AppError> {
    let hashed = tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut thread_rng());
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
    })
    .await
    .map_err(AppError::internal)?;
    hashed.map_err(AppError::internal)
}

async fn verify_password(password: String, stored_hash: String) -> Result<bool, AppError> {
    let verdict = tokio::task::spawn_blocking(move || -> Result<bool, password_hash::Error> {
        let parsed = PasswordHash::new(&stored_hash)?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(AppError::internal)?;
    verdict.map_err(AppError::internal)
}

pub async fn register(
    State(state): State<AppState>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    jar: CookieJar,
    ApiJson(payload): ApiJson<AuthRequest>,
) -> Result<Response, AppError> {
    check_rate_limit(&state, Endpoint::Register, &headers, peer).await?;
    let email = normalize_email(&payload.email)?;
    validate_password(&payload.password)?;

    if state.db.find_user_by_email(&email).await?.is_some() {
        return Err(AppError::Conflict("email already registered".to_string()));
    }
    let hash = hash_password(payload.password).await?;
    // The unique email index turns a concurrent duplicate into a 409 here too.
    let user = state.db.create_user(&email, &hash).await?;
    let jar = start_session(&state, jar, &user._id).await?;
    Ok((jar, Json(json!({ "id": user._id, "email": user.email }))).into_response())
}

pub async fn login(
    State(state): State<AppState>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    jar: CookieJar,
    ApiJson(payload): ApiJson<AuthRequest>,
) -> Result<Response, AppError> {
    check_rate_limit(&state, Endpoint::Login, &headers, peer).await?;
    let email = normalize_email(&payload.email)?;
    validate_password(&payload.password)?;

    let user = state
        .db
        .find_user_by_email(&email)
        .await?
        .ok_or(AppError::Unauthorized)?;
    // Google-only accounts have no password to check.
    let stored_hash = user.password_hash.clone().ok_or(AppError::Unauthorized)?;
    if !verify_password(payload.password, stored_hash).await? {
        return Err(AppError::Unauthorized);
    }

    let jar = start_session(&state, jar, &user._id).await?;
    Ok((jar, Json(json!({ "id": user._id, "email": user.email }))).into_response())
}

pub async fn logout(State(state): State<AppState>, jar: CookieJar) -> Response {
    if let Some(session_id) = session_id(&jar) {
        // Still clear the cookie: the user asked to sign out on this device.
        if let Err(err) = state.db.delete_session(&session_id).await {
            tracing::error!(error = %err, "failed to delete session on logout");
        }
    }
    let jar = jar.remove(removal_cookie(SESSION_COOKIE));
    (jar, StatusCode::NO_CONTENT).into_response()
}

pub async fn me(
    State(state): State<AppState>,
    jar: CookieJar,
    private_jar: PrivateCookieJar,
) -> Result<Response, AppError> {
    let identity = resolve_identity(&state, &jar, &private_jar)
        .await?
        .filter(|identity| identity.authenticated)
        .ok_or(AppError::Unauthorized)?;
    let rating = state.db.get_rating(&identity.user_id).await?;
    let body = MeBody {
        user_id: identity.user_id,
        email: identity.email,
        theme: identity.theme,
        rating: RatingSummary::from(&rating),
    };
    Ok(Json(body).into_response())
}

/// The caller's identity, creating an encrypted guest cookie when there is none.
pub async fn guest(
    State(state): State<AppState>,
    jar: CookieJar,
    private_jar: PrivateCookieJar,
) -> Result<Response, AppError> {
    if let Some(identity) = resolve_identity(&state, &jar, &private_jar).await? {
        let rating = state.db.get_rating(&identity.user_id).await?;
        let body = GuestBody {
            guest_id: identity.user_id,
            authenticated: identity.authenticated,
            email: identity.email,
            theme: identity.theme,
            rating: RatingSummary::from(&rating),
        };
        return Ok(Json(body).into_response());
    }
    let (guest_id, private_jar) = mint_guest(&state, private_jar);
    // A guest minted just now has never played, so no database lookup is needed.
    let rating = PlayerRating::unrated(&guest_id, rating_display_name(&guest_id, None));
    let body = GuestBody {
        rating: RatingSummary::from(&rating),
        guest_id,
        authenticated: false,
        email: None,
        theme: guest_theme(&jar),
    };
    Ok((private_jar, Json(body)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_is_trimmed_and_lowercased() {
        assert_eq!(
            normalize_email("  Alice@Example.COM ").unwrap(),
            "alice@example.com"
        );
    }

    #[test]
    fn malformed_emails_are_rejected() {
        for bad in [
            "",
            "   ",
            "alice",
            "@example.com",
            "alice@",
            "a@b@c",
            "a b@c.d",
        ] {
            assert!(normalize_email(bad).is_err(), "accepted {bad:?}");
        }
        let too_long = format!("{}@example.com", "a".repeat(250));
        assert!(normalize_email(&too_long).is_err());
    }

    #[test]
    fn password_length_bounds_are_inclusive() {
        assert!(validate_password(&"x".repeat(7)).is_err());
        assert!(validate_password(&"x".repeat(8)).is_ok());
        assert!(validate_password(&"x".repeat(128)).is_ok());
        assert!(validate_password(&"x".repeat(129)).is_err());
    }

    #[tokio::test]
    async fn hashed_password_verifies_and_wrong_password_does_not() {
        let hash = hash_password("correct horse".to_string()).await.unwrap();
        assert!(verify_password("correct horse".to_string(), hash.clone())
            .await
            .unwrap());
        assert!(!verify_password("wrong horse!".to_string(), hash)
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn corrupt_stored_hash_is_an_internal_error() {
        let result = verify_password("whatever1".to_string(), "not-a-hash".to_string()).await;
        assert!(matches!(result, Err(AppError::Internal(_))));
    }
}
