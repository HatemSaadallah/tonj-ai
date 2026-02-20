use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub _id: String,
    pub email: String,
    #[serde(default)]
    pub password_hash: Option<String>,
    #[serde(default)]
    pub google_id: Option<String>,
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
