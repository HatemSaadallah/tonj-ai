//! Who is calling: a logged-in user (`tonj_session`) or a guest (encrypted `tonj_guest`).
//! Identity comes only from cookies; query parameters and headers are never trusted.

use crate::app::error::AppError;
use crate::app::state::{AppState, UserId};
use crate::infra::models::{PlayerTheme, User};
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum_extra::extract::cookie::{Cookie, CookieJar, PrivateCookieJar, SameSite};
use chrono::Utc;
use time::Duration;

pub const SESSION_COOKIE: &str = "tonj_session";
pub const GUEST_COOKIE: &str = "tonj_guest";
pub const OAUTH_STATE_COOKIE: &str = "tonj_oauth_state";
/// Guests' saved theme, so it survives across visits without an account.
pub const THEME_COOKIE: &str = "tonj_theme";

const SESSION_MAX_AGE: Duration = Duration::days(crate::infra::db::SESSION_TTL_DAYS);
const GUEST_MAX_AGE: Duration = Duration::days(30);
const OAUTH_STATE_MAX_AGE: Duration = Duration::seconds(600);
const THEME_MAX_AGE: Duration = Duration::days(365);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedIdentity {
    pub user_id: String,
    pub authenticated: bool,
    pub email: Option<String>,
    /// From the user's profile when signed in, else from the guest's theme cookie.
    pub theme: PlayerTheme,
}

/// The caller's identity: a valid, unexpired session wins over a guest cookie.
/// `Ok(None)` means the caller has neither.
pub async fn resolve_identity(
    state: &AppState,
    jar: &CookieJar,
    private_jar: &PrivateCookieJar,
) -> Result<Option<ResolvedIdentity>, AppError> {
    if let Some(identity) = session_identity(state, jar).await? {
        return Ok(Some(identity));
    }
    Ok(guest_id(private_jar).map(|user_id| ResolvedIdentity {
        user_id,
        authenticated: false,
        email: None,
        theme: guest_theme(jar),
    }))
}

async fn session_identity(
    state: &AppState,
    jar: &CookieJar,
) -> Result<Option<ResolvedIdentity>, AppError> {
    let Some(session_id) = session_id(jar) else {
        return Ok(None);
    };
    let Some(session) = state.db.get_session(&session_id).await? else {
        return Ok(None);
    };
    if session.expires_at < Utc::now() {
        return Ok(None);
    }
    let Some(user) = state.db.find_user_by_id(&session.user_id).await? else {
        return Ok(None);
    };
    Ok(Some(ResolvedIdentity {
        theme: profile_theme(&user),
        user_id: user._id,
        authenticated: true,
        email: Some(user.email),
    }))
}

/// The user's saved theme; anything unrecognised in the database means the default.
fn profile_theme(user: &User) -> PlayerTheme {
    PlayerTheme::from_str_opt(&user.theme).unwrap_or_default()
}

/// A guest's theme from its cookie; missing or unknown values mean the default.
pub fn guest_theme(jar: &CookieJar) -> PlayerTheme {
    jar.get(THEME_COOKIE)
        .and_then(|cookie| PlayerTheme::from_str_opt(cookie.value()))
        .unwrap_or_default()
}

pub fn session_id(jar: &CookieJar) -> Option<String> {
    jar.get(SESSION_COOKIE)
        .map(|c| c.value().to_string())
        .filter(|v| !v.is_empty())
}

/// Guest ID from the encrypted cookie; tampered or foreign cookies decrypt to nothing.
pub fn guest_id(private_jar: &PrivateCookieJar) -> Option<String> {
    private_jar
        .get(GUEST_COOKIE)
        .map(|c| c.value().to_string())
        .filter(|v| uuid::Uuid::parse_str(v).is_ok())
}

fn base_cookie(
    name: &'static str,
    value: String,
    secure: bool,
    max_age: Duration,
) -> Cookie<'static> {
    Cookie::build((name, value))
        .http_only(true)
        .secure(secure)
        .same_site(SameSite::Lax)
        .path("/")
        .max_age(max_age)
        .build()
}

pub fn session_cookie(state: &AppState, session_id: &str) -> Cookie<'static> {
    base_cookie(
        SESSION_COOKIE,
        session_id.to_string(),
        state.config.cookie_secure,
        SESSION_MAX_AGE,
    )
}

pub fn guest_cookie(state: &AppState, guest_id: &str) -> Cookie<'static> {
    base_cookie(
        GUEST_COOKIE,
        guest_id.to_string(),
        state.config.cookie_secure,
        GUEST_MAX_AGE,
    )
}

pub fn oauth_state_cookie(state: &AppState, oauth_state: &str) -> Cookie<'static> {
    base_cookie(
        OAUTH_STATE_COOKIE,
        oauth_state.to_string(),
        state.config.cookie_secure,
        OAUTH_STATE_MAX_AGE,
    )
}

pub fn theme_cookie(state: &AppState, theme: PlayerTheme) -> Cookie<'static> {
    base_cookie(
        THEME_COOKIE,
        theme.as_str().to_string(),
        state.config.cookie_secure,
        THEME_MAX_AGE,
    )
}

/// A cookie that matches `name` at `Path=/` so the browser deletes the right one.
pub fn removal_cookie(name: &'static str) -> Cookie<'static> {
    Cookie::build((name, "")).path("/").build()
}

/// Open a database session for `user_id` and set its cookie.
pub async fn start_session(
    state: &AppState,
    jar: CookieJar,
    user_id: &str,
) -> Result<CookieJar, AppError> {
    let session = state.db.create_session(user_id.to_string()).await?;
    Ok(jar.add(session_cookie(state, &session._id)))
}

/// A fresh guest ID, with its encrypted cookie added to the jar.
pub fn mint_guest(state: &AppState, private_jar: PrivateCookieJar) -> (String, PrivateCookieJar) {
    let guest_id = uuid::Uuid::new_v4().to_string();
    let private_jar = private_jar.add(guest_cookie(state, &guest_id));
    (guest_id, private_jar)
}

/// Middleware for routes that need an identity. Callers without one get a new
/// encrypted guest cookie, so the ID in `UserId` is always one the client holds.
pub async fn ensure_identity(
    State(state): State<AppState>,
    jar: CookieJar,
    private_jar: PrivateCookieJar,
    mut req: Request,
    next: Next,
) -> Result<Response, AppError> {
    if let Some(identity) = resolve_identity(&state, &jar, &private_jar).await? {
        req.extensions_mut().insert(UserId(identity.user_id));
        return Ok(next.run(req).await);
    }
    let (new_guest, private_jar) = mint_guest(&state, private_jar);
    req.extensions_mut().insert(UserId(new_guest));
    let response = next.run(req).await;
    Ok((private_jar, response).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::derive_cookie_key;
    use axum::http::header::{COOKIE, SET_COOKIE};
    use axum::http::HeaderMap;

    /// Round-trip a cookie through Set-Cookie and back into a request jar.
    fn reopen(sealed: PrivateCookieJar, secret: &str) -> (String, PrivateCookieJar) {
        let response = sealed.into_response();
        let set_cookie = response.headers()[SET_COOKIE].to_str().unwrap().to_string();
        let pair = set_cookie.split(';').next().unwrap().to_string();
        let mut headers = HeaderMap::new();
        headers.insert(COOKIE, pair.parse().unwrap());
        (
            set_cookie,
            PrivateCookieJar::from_headers(&headers, derive_cookie_key(secret)),
        )
    }

    #[test]
    fn guest_cookie_is_encrypted_and_reopens_with_the_same_secret() {
        let guest = uuid::Uuid::new_v4().to_string();
        let sealed = PrivateCookieJar::new(derive_cookie_key("s3cret"))
            .add(Cookie::new(GUEST_COOKIE, guest.clone()));
        let (set_cookie, reopened) = reopen(sealed, "s3cret");
        assert!(!set_cookie.contains(&guest), "guest id visible in cookie");
        assert_eq!(guest_id(&reopened), Some(guest));
    }

    #[test]
    fn guest_cookie_from_another_secret_is_rejected() {
        let guest = uuid::Uuid::new_v4().to_string();
        let sealed =
            PrivateCookieJar::new(derive_cookie_key("one")).add(Cookie::new(GUEST_COOKIE, guest));
        let (_, reopened) = reopen(sealed, "two");
        assert_eq!(guest_id(&reopened), None);
    }

    #[test]
    fn plaintext_guest_cookie_is_rejected() {
        let mut headers = HeaderMap::new();
        let forged = format!("{GUEST_COOKIE}={}", uuid::Uuid::new_v4());
        headers.insert(COOKIE, forged.parse().unwrap());
        let jar = PrivateCookieJar::from_headers(&headers, derive_cookie_key("s3cret"));
        assert_eq!(guest_id(&jar), None);
    }

    #[test]
    fn cookies_carry_the_required_attributes() {
        let cookie = base_cookie(GUEST_COOKIE, "v".into(), true, GUEST_MAX_AGE);
        assert_eq!(cookie.http_only(), Some(true));
        assert_eq!(cookie.secure(), Some(true));
        assert_eq!(cookie.same_site(), Some(SameSite::Lax));
        assert_eq!(cookie.path(), Some("/"));
        assert_eq!(cookie.max_age(), Some(Duration::days(30)));
        assert_eq!(SESSION_MAX_AGE, Duration::days(7));
        assert_eq!(OAUTH_STATE_MAX_AGE, Duration::seconds(600));
    }

    fn jar_with(cookie_header: &str) -> CookieJar {
        let mut headers = HeaderMap::new();
        headers.insert(COOKIE, cookie_header.parse().unwrap());
        CookieJar::from_headers(&headers)
    }

    #[test]
    fn guest_theme_comes_from_a_valid_theme_cookie() {
        let jar = jar_with(&format!("{THEME_COOKIE}=oasis"));
        assert_eq!(guest_theme(&jar), PlayerTheme::Oasis);
    }

    #[test]
    fn missing_or_unknown_theme_cookie_means_velvet() {
        assert_eq!(guest_theme(&CookieJar::new()), PlayerTheme::Velvet);
        let jar = jar_with(&format!("{THEME_COOKIE}=neon"));
        assert_eq!(guest_theme(&jar), PlayerTheme::Velvet);
    }

    #[test]
    fn unknown_stored_profile_theme_means_velvet() {
        let user = User {
            _id: "u1".into(),
            email: "a@b.c".into(),
            password_hash: None,
            google_id: None,
            created_at: Utc::now(),
            theme: "Crimson".into(),
        };
        assert_eq!(profile_theme(&user), PlayerTheme::Velvet);
        let user = User {
            theme: "crimson".into(),
            ..user
        };
        assert_eq!(profile_theme(&user), PlayerTheme::Crimson);
    }

    #[test]
    fn removal_cookie_targets_root_path() {
        assert_eq!(removal_cookie(SESSION_COOKIE).path(), Some("/"));
    }
}
