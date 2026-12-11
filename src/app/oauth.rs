//! Google sign-in (OAuth 2.0 authorization-code flow with a CSRF `state` cookie).

use crate::app::error::AppError;
use crate::app::identity::{oauth_state_cookie, removal_cookie, start_session, OAUTH_STATE_COOKIE};
use crate::app::state::AppState;
use crate::infra::db::GoogleLinkError;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use axum_extra::extract::cookie::{CookieJar, PrivateCookieJar};
use serde::Deserialize;
use std::sync::OnceLock;
use std::time::Duration;
use url::Url;

const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v3/userinfo";

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn http_client() -> &'static reqwest::Client {
    HTTP_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default()
    })
}

/// Reasons a sign-in bounces back to `/login?error=…`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoginError {
    InvalidState,
    EmailExists,
    EmailUnverified,
    EmailMissing,
    OauthFailed,
}

impl LoginError {
    fn redirect(self) -> Redirect {
        let code = match self {
            LoginError::InvalidState => "invalid_state",
            LoginError::EmailExists => "email_exists",
            LoginError::EmailUnverified => "email_unverified",
            LoginError::EmailMissing => "email_missing",
            LoginError::OauthFailed => "oauth_failed",
        };
        Redirect::to(&format!("/login?error={code}"))
    }
}

struct GoogleCredentials<'a> {
    client_id: &'a str,
    client_secret: &'a str,
    redirect_uri: String,
}

fn google_credentials(state: &AppState) -> Result<GoogleCredentials<'_>, AppError> {
    let Some((client_id, client_secret)) = state.config.google_client() else {
        return Err(AppError::BadRequest(
            "Google sign-in is not configured".to_string(),
        ));
    };
    let base_url = state.config.base_url.trim_end_matches('/');
    Ok(GoogleCredentials {
        client_id,
        client_secret,
        redirect_uri: format!("{base_url}/api/auth/google/callback"),
    })
}

pub async fn google_redirect(
    State(state): State<AppState>,
    private_jar: PrivateCookieJar,
) -> Result<Response, AppError> {
    let credentials = google_credentials(&state)?;
    let oauth_state = uuid::Uuid::new_v4().to_string();
    let auth_url = Url::parse_with_params(
        GOOGLE_AUTH_URL,
        &[
            ("client_id", credentials.client_id),
            ("redirect_uri", credentials.redirect_uri.as_str()),
            ("response_type", "code"),
            ("scope", "openid email profile"),
            ("state", oauth_state.as_str()),
        ],
    )
    .map_err(AppError::internal)?;
    let private_jar = private_jar.add(oauth_state_cookie(&state, &oauth_state));
    Ok((private_jar, Redirect::temporary(auth_url.as_str())).into_response())
}

#[derive(Deserialize)]
pub struct GoogleCallbackQuery {
    code: Option<String>,
    error: Option<String>,
    state: Option<String>,
}

#[derive(Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
}

#[derive(Deserialize)]
struct GoogleUserInfo {
    sub: String,
    email: Option<String>,
    email_verified: Option<bool>,
}

/// The callback's `state` must equal the one we stored before redirecting to Google.
fn state_matches(expected: Option<&str>, received: Option<&str>) -> bool {
    matches!((expected, received), (Some(e), Some(r)) if !e.is_empty() && e == r)
}

pub async fn google_callback(
    State(state): State<AppState>,
    Query(query): Query<GoogleCallbackQuery>,
    jar: CookieJar,
    private_jar: PrivateCookieJar,
) -> Response {
    let expected_state = private_jar
        .get(OAUTH_STATE_COOKIE)
        .map(|c| c.value().to_string());
    // The state cookie is single-use: it is cleared on every outcome, errors included.
    let private_jar = private_jar.remove(removal_cookie(OAUTH_STATE_COOKIE));
    let outcome = complete_google_login(&state, &query, expected_state.as_deref(), jar).await;
    (private_jar, outcome.into_response()).into_response()
}

async fn complete_google_login(
    state: &AppState,
    query: &GoogleCallbackQuery,
    expected_state: Option<&str>,
    jar: CookieJar,
) -> Result<Response, AppError> {
    if !state_matches(expected_state, query.state.as_deref()) {
        tracing::warn!("Google OAuth callback with missing or mismatched state");
        return Ok(LoginError::InvalidState.redirect().into_response());
    }
    if let Some(err) = &query.error {
        tracing::warn!(error = %err, "Google OAuth returned an error");
        return Ok(LoginError::OauthFailed.redirect().into_response());
    }
    let Some(code) = query.code.as_deref() else {
        return Ok(LoginError::OauthFailed.redirect().into_response());
    };

    let credentials = google_credentials(state)?;
    let user_info = match fetch_google_user(&credentials, code).await {
        Ok(info) => info,
        Err(err) => {
            tracing::error!(error = %err, "Google sign-in failed");
            return Ok(LoginError::OauthFailed.redirect().into_response());
        }
    };

    let linked = state
        .db
        .create_or_update_google_user(
            &user_info.sub,
            user_info.email.as_deref(),
            user_info.email_verified,
        )
        .await;
    let user = match linked {
        Ok(user) => user,
        Err(GoogleLinkError::EmailTaken) => {
            return Ok(LoginError::EmailExists.redirect().into_response())
        }
        Err(GoogleLinkError::UnverifiedEmail) => {
            return Ok(LoginError::EmailUnverified.redirect().into_response())
        }
        Err(GoogleLinkError::MissingEmail) => {
            return Ok(LoginError::EmailMissing.redirect().into_response())
        }
        Err(GoogleLinkError::Db(err)) => return Err(err.into()),
    };

    let jar = start_session(state, jar, &user._id).await?;
    Ok((jar, Redirect::to("/")).into_response())
}

async fn fetch_google_user(
    credentials: &GoogleCredentials<'_>,
    code: &str,
) -> Result<GoogleUserInfo, reqwest::Error> {
    let token: GoogleTokenResponse = http_client()
        .post(GOOGLE_TOKEN_URL)
        .form(&[
            ("code", code),
            ("client_id", credentials.client_id),
            ("client_secret", credentials.client_secret),
            ("redirect_uri", credentials.redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    http_client()
        .get(GOOGLE_USERINFO_URL)
        .bearer_auth(&token.access_token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_must_be_present_and_equal() {
        assert!(state_matches(Some("abc"), Some("abc")));
        assert!(!state_matches(Some("abc"), Some("abd")));
        assert!(!state_matches(None, Some("abc")));
        assert!(!state_matches(Some("abc"), None));
        assert!(!state_matches(None, None));
        assert!(!state_matches(Some(""), Some("")));
    }

    #[test]
    fn userinfo_without_email_fields_still_parses() {
        let info: GoogleUserInfo = serde_json::from_str(r#"{"sub":"123"}"#).unwrap();
        assert_eq!(info.sub, "123");
        assert_eq!(info.email, None);
        assert_eq!(info.email_verified, None);
    }

    #[test]
    fn login_errors_redirect_with_their_code() {
        let response = LoginError::EmailExists.redirect().into_response();
        assert_eq!(response.headers()["location"], "/login?error=email_exists");
        let response = LoginError::InvalidState.redirect().into_response();
        assert_eq!(response.headers()["location"], "/login?error=invalid_state");
    }
}
