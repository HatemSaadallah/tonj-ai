use crate::app::chat::{ChatEntry, ReactionEvent};
use crate::app::match_manager::MatchManager;
use crate::app::matchmaking::MatchmakingQueue;
use crate::app::rate_limit::RateLimiter;
use crate::domain::viewer::ViewerGameState;
use crate::infra::db::MongoRepo;
use crate::infra::models::{AiDifficulty, MatchMode, MatchStatus};
use axum::extract::FromRef;
use axum_extra::extract::cookie::Key;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::env;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Frontend dev servers allowed by default in addition to `BASE_URL`.
const DEFAULT_CORS_ORIGINS: &[&str] = &[
    "http://localhost:3000",
    "http://localhost:3001",
    "http://localhost:3002",
    "http://localhost:5173",
    "http://127.0.0.1:3000",
    "http://127.0.0.1:3001",
    "http://127.0.0.1:3002",
    "http://127.0.0.1:5173",
];

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub db: MongoRepo,
    pub matches: MatchManager,
    pub matchmaking: Arc<MatchmakingQueue>,
    pub rate_limiter: Arc<Mutex<RateLimiter>>,
    pub cookie_key: Key,
}

impl AppState {
    pub fn new(config: AppConfig, db: MongoRepo, matches: MatchManager) -> Self {
        let cookie_key = derive_cookie_key(&config.cookie_secret);
        let matchmaking = Arc::new(MatchmakingQueue::new(Arc::new(matches.clone())));
        Self {
            config,
            db,
            matches,
            matchmaking,
            rate_limiter: Arc::new(Mutex::new(RateLimiter::default())),
            cookie_key,
        }
    }
}

impl FromRef<AppState> for Key {
    fn from_ref(state: &AppState) -> Self {
        state.cookie_key.clone()
    }
}

/// Stretch any `COOKIE_SECRET` into the 64-byte master key `Key::from` needs
/// (it panics on shorter input): SHA-256(secret || "enc") || SHA-256(secret || "mac").
pub fn derive_cookie_key(secret: &str) -> Key {
    let half = |label: &[u8]| {
        Sha256::new()
            .chain_update(secret.as_bytes())
            .chain_update(label)
            .finalize()
    };
    let mut master = [0u8; 64];
    master[..32].copy_from_slice(&half(b"enc"));
    master[32..].copy_from_slice(&half(b"mac"));
    Key::from(&master)
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub bind_addr: String,
    pub mongo_uri: String,
    pub mongo_db: String,
    pub cookie_secret: String,
    pub cookie_secure: bool,
    pub google_client_id: Option<String>,
    pub google_client_secret: Option<String>,
    pub base_url: String,
    pub cors_origins: Vec<String>,
}

impl AppConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let base_url = env::var("BASE_URL").unwrap_or_else(|_| "http://localhost:3000".to_string());
        let cors_origins = cors_origins(env::var("CORS_ORIGINS").ok().as_deref(), &base_url);
        Ok(Self {
            bind_addr: env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:3000".to_string()),
            mongo_uri: env::var("MONGO_URI")
                .unwrap_or_else(|_| "mongodb://mongodb:27017".to_string()),
            mongo_db: env::var("MONGO_DB").unwrap_or_else(|_| "tonj".to_string()),
            cookie_secret: env::var("COOKIE_SECRET").unwrap_or_else(|_| {
                // The fallback is public, so anyone could forge guest cookies with it.
                tracing::warn!("COOKIE_SECRET is not set; using the insecure development default");
                "dev-only-secret-please-change".to_string()
            }),
            cookie_secure: env::var("COOKIE_SECURE")
                .unwrap_or_else(|_| "false".to_string())
                .parse()
                .unwrap_or(false),
            google_client_id: env::var("GOOGLE_CLIENT_ID").ok(),
            google_client_secret: env::var("GOOGLE_CLIENT_SECRET").ok(),
            base_url,
            cors_origins,
        })
    }
}

impl AppConfig {
    /// Google OAuth client ID and secret, when sign-in with Google is configured.
    pub fn google_client(&self) -> Option<(&str, &str)> {
        let client_id = self.google_client_id.as_deref()?;
        let client_secret = self.google_client_secret.as_deref()?;
        Some((client_id, client_secret))
    }
}

/// Origins from a comma-separated `CORS_ORIGINS` value (or the dev defaults when
/// unset/blank), plus `base_url`, without trailing slashes or duplicates.
pub fn cors_origins(configured: Option<&str>, base_url: &str) -> Vec<String> {
    let configured: Vec<&str> = configured
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|o| !o.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let listed = if configured.is_empty() {
        DEFAULT_CORS_ORIGINS.to_vec()
    } else {
        configured
    };
    let mut origins: Vec<String> = Vec::new();
    for origin in listed.into_iter().chain([base_url]) {
        let origin = origin.trim_end_matches('/').to_string();
        if !origin.is_empty() && !origins.contains(&origin) {
            origins.push(origin);
        }
    }
    origins
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateMatchRequest {
    pub mode: MatchMode,
    pub difficulty: Option<AiDifficulty>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoinMatchRequest {
    pub invite_code: String,
}

/// Match summary for REST clients. Player and winner names are display names
/// ("Player 1", "AI Falcon"), never raw user IDs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchMetadata {
    pub id: String,
    pub status: MatchStatus,
    pub players: Vec<String>,
    pub invite_code: String,
    pub updated_at: DateTime<Utc>,
    pub winner: Option<String>,
    pub mode: MatchMode,
    pub ai_profile: Option<String>,
    /// The caller's seat.
    pub viewer_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsClientMessage {
    pub kind: String,
    #[serde(default)]
    pub payload: serde_json::Value,
}

/// Everything the server sends over a match socket; mirrors `ServerMessage` in
/// `frontend/src/game-types.ts`.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum WsServerMessage {
    MatchState(ViewerGameState),
    /// The event that produced this update is `state.last_event`.
    MatchUpdate {
        state: ViewerGameState,
        version: u64,
    },
    Pong {},
    Error {
        reason: String,
    },
    /// Recent PvP chat, sent once right after `MatchState` when there is any.
    ChatHistory {
        messages: Vec<ChatEntry>,
    },
    ChatMessage(ChatEntry),
    Reaction(ReactionEvent),
}

impl WsServerMessage {
    pub fn error(reason: impl Into<String>) -> Self {
        Self::Error {
            reason: reason.into(),
        }
    }
}

/// The caller's identity (logged-in user or guest), set by the `ensure_identity` middleware.
#[derive(Debug, Clone)]
pub struct UserId(pub String);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_key_derivation_accepts_short_secrets() {
        let key = derive_cookie_key("x");
        assert_eq!(key.master().len(), 64);
    }

    #[test]
    fn different_secrets_give_different_keys() {
        assert_ne!(
            derive_cookie_key("one").master(),
            derive_cookie_key("two").master()
        );
    }

    #[test]
    fn cors_defaults_include_dev_servers_and_base_url() {
        let origins = cors_origins(None, "https://tonj.example/");
        assert!(origins.contains(&"http://localhost:5173".to_string()));
        assert!(origins.contains(&"http://127.0.0.1:3002".to_string()));
        assert_eq!(
            origins.last().map(String::as_str),
            Some("https://tonj.example")
        );
    }

    #[test]
    fn cors_env_list_replaces_defaults() {
        let origins = cors_origins(
            Some(" https://a.example, ,https://b.example "),
            "https://a.example",
        );
        assert_eq!(origins, vec!["https://a.example", "https://b.example"]);
    }

    #[test]
    fn create_match_request_rejects_unknown_mode_and_difficulty() {
        let bad_mode = serde_json::from_str::<CreateMatchRequest>(r#"{"mode":"solo"}"#);
        let bad_level =
            serde_json::from_str::<CreateMatchRequest>(r#"{"mode":"pvai","difficulty":"godlike"}"#);
        assert!(bad_mode.is_err());
        assert!(bad_level.is_err());
        let ok =
            serde_json::from_str::<CreateMatchRequest>(r#"{"mode":"pvai","difficulty":"insane"}"#)
                .unwrap();
        assert_eq!(ok.mode, MatchMode::Pvai);
        assert_eq!(ok.difficulty, Some(AiDifficulty::Insane));
    }
}
