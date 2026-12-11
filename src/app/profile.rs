//! Per-player preferences. Signed-in users keep them in MongoDB; everyone also
//! gets a cookie so guests keep their choice across visits.

use crate::app::error::{ApiJson, AppError};
use crate::app::identity::{resolve_identity, theme_cookie};
use crate::app::state::AppState;
use crate::infra::models::PlayerTheme;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::Json;
use axum_extra::extract::cookie::{CookieJar, PrivateCookieJar};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeBody {
    pub theme: PlayerTheme,
}

/// `POST /api/profile/theme`: save the caller's theme. Unknown themes are a 400.
pub async fn save_theme(
    State(state): State<AppState>,
    jar: CookieJar,
    private_jar: PrivateCookieJar,
    ApiJson(body): ApiJson<ThemeBody>,
) -> Result<Response, AppError> {
    let identity = resolve_identity(&state, &jar, &private_jar).await?;
    let signed_in = identity.filter(|identity| identity.authenticated);
    if let Some(identity) = signed_in {
        state
            .db
            .update_user_theme(&identity.user_id, body.theme)
            .await?;
    }
    let jar = jar.add(theme_cookie(&state, body.theme));
    Ok((jar, Json(body)).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::auth;
    use crate::app::match_manager::MatchManager;
    use crate::app::state::AppConfig;
    use crate::infra::db::MongoRepo;
    use axum::body::{to_bytes, Body};
    use axum::extract::FromRequest;
    use axum::http::header::{CONTENT_TYPE, COOKIE, SET_COOKIE};
    use axum::http::{HeaderMap, Request, StatusCode};
    use mongodb::options::ClientOptions;

    /// App state whose database is never reachable; guest requests must not need it.
    async fn offline_state() -> AppState {
        let options = ClientOptions::parse("mongodb://127.0.0.1:9").await.unwrap();
        let client = mongodb::Client::with_options(options).unwrap();
        let repo = MongoRepo::from_database(client.database("tonj_test"));
        let config = AppConfig {
            bind_addr: "127.0.0.1:0".into(),
            mongo_uri: String::new(),
            mongo_db: "tonj_test".into(),
            cookie_secret: "test-secret".into(),
            cookie_secure: true,
            google_client_id: None,
            google_client_secret: None,
            base_url: "http://localhost:3000".into(),
            cors_origins: Vec::new(),
        };
        let matches = MatchManager::new(repo.clone(), None);
        AppState::new(config, repo, matches)
    }

    fn jars(state: &AppState, cookie_header: Option<&str>) -> (CookieJar, PrivateCookieJar) {
        let mut headers = HeaderMap::new();
        if let Some(cookies) = cookie_header {
            headers.insert(COOKIE, cookies.parse().unwrap());
        }
        let private_jar = PrivateCookieJar::from_headers(&headers, state.cookie_key.clone());
        (CookieJar::from_headers(&headers), private_jar)
    }

    async fn json_body(response: Response) -> serde_json::Value {
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn theme_set_cookie(response: &Response) -> String {
        response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .map(|value| value.to_str().unwrap().to_string())
            .find(|value| value.starts_with("tonj_theme="))
            .expect("theme cookie set")
    }

    #[tokio::test]
    async fn guest_theme_is_saved_in_a_year_long_cookie() {
        let state = offline_state().await;
        let (jar, private_jar) = jars(&state, None);
        let body = ThemeBody {
            theme: PlayerTheme::Midnight,
        };

        let response = save_theme(State(state), jar, private_jar, ApiJson(body))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let cookie = theme_set_cookie(&response);
        assert!(cookie.starts_with("tonj_theme=midnight;"), "{cookie}");
        assert!(cookie.contains("Path=/"), "{cookie}");
        assert!(cookie.contains("SameSite=Lax"), "{cookie}");
        assert!(cookie.contains("Secure"), "{cookie}");
        assert!(cookie.contains("Max-Age=31536000"), "{cookie}");
        assert_eq!(
            json_body(response).await,
            serde_json::json!({ "theme": "midnight" })
        );
    }

    #[tokio::test]
    async fn unknown_theme_is_a_bad_request() {
        for body in [r#"{"theme":"neon"}"#, r#"{"theme":"Velvet"}"#, "{}"] {
            let request = Request::post("/api/profile/theme")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(body))
                .unwrap();
            let rejection = ApiJson::<ThemeBody>::from_request(request, &())
                .await
                .unwrap_err();
            assert_eq!(rejection.status(), StatusCode::BAD_REQUEST, "{body}");
        }
    }

    #[tokio::test]
    async fn guest_endpoint_reports_the_saved_theme() {
        let state = offline_state().await;
        let (jar, private_jar) = jars(&state, Some("tonj_theme=crimson"));

        let response = auth::guest(State(state), jar, private_jar).await.unwrap();

        let body = json_body(response).await;
        assert_eq!(body["theme"], "crimson");
        assert_eq!(body["authenticated"], false);
    }

    #[tokio::test]
    async fn new_guest_without_a_theme_gets_velvet() {
        let state = offline_state().await;
        let (jar, private_jar) = jars(&state, None);

        let response = auth::guest(State(state), jar, private_jar).await.unwrap();

        assert_eq!(json_body(response).await["theme"], "velvet");
    }
}
