use crate::db::MongoRepo;
use crate::match_manager::MatchManager;
use chrono::{DateTime, Utc};
use leptos::LeptosOptions;
use serde::{Deserialize, Serialize};
use std::env;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct AppState {
    pub config: AppConfig,
    pub db: MongoRepo,
    pub matches: MatchManager,
    pub leptos_options: LeptosOptions,
    pub rate_limiter: Arc<RwLock<RateLimiter>>,
}

impl AppState {
    pub fn new(
        config: AppConfig,
        db: MongoRepo,
        matches: MatchManager,
        leptos_options: LeptosOptions,
    ) -> Self {
        Self {
            config,
            db,
            matches,
            leptos_options,
            rate_limiter: Arc::new(RwLock::new(RateLimiter::default())),
        }
    }
}

impl axum::extract::FromRef<AppState> for leptos::LeptosOptions {
    fn from_ref(state: &AppState) -> Self {
        state.leptos_options.clone()
    }
}

#[derive(Debug, Clone)]
pub struct UserId(pub String);

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub bind_addr: String,
    pub mongo_uri: String,
    pub mongo_db: String,
    pub cookie_secret: String,
    pub cookie_secure: bool,
}

impl AppConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            bind_addr: env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:3000".to_string()),
            mongo_uri: env::var("MONGO_URI")
                .unwrap_or_else(|_| "mongodb://mongodb:27017".to_string()),
            mongo_db: env::var("MONGO_DB").unwrap_or_else(|_| "tonj".to_string()),
            cookie_secret: env::var("COOKIE_SECRET")
                .unwrap_or_else(|_| "dev-only-secret-please-change".to_string()),
            cookie_secure: env::var("COOKIE_SECURE")
                .unwrap_or_else(|_| "false".to_string())
                .parse()
                .unwrap_or(false),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub _id: String,
    pub email: String,
    pub password_hash: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub _id: String,
    pub user_id: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchDocument {
    pub _id: String,
    pub status: String,
    pub players: Vec<String>,
    pub invite_code: String,
    pub state_json: String,
    pub updated_at: DateTime<Utc>,
    pub winner: Option<String>,
    pub mode: String,
    pub ai_profile: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateMatchRequest {
    pub mode: String,
    pub difficulty: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JoinMatchRequest {
    pub invite_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchMetadata {
    pub id: String,
    pub status: String,
    pub players: Vec<String>,
    pub invite_code: String,
    pub updated_at: DateTime<Utc>,
    pub winner: Option<String>,
    pub mode: String,
    pub ai_profile: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsClientMessage {
    pub kind: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsServerMessage {
    pub kind: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct TokenBucket {
    pub tokens: f64,
    pub last_refill: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct RateLimiter {
    pub buckets: std::collections::HashMap<String, TokenBucket>,
    pub capacity: f64,
    pub refill_per_second: f64,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self {
            buckets: std::collections::HashMap::new(),
            capacity: 10.0,
            refill_per_second: 0.2,
        }
    }
}
