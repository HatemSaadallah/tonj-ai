use crate::domain::elo::{ai_elo, DEFAULT_ELO};
use crate::domain::viewer::SeatRatings;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Characters of a guest's ID shown in its leaderboard name.
const GUEST_TAG_LENGTH: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub _id: String,
    pub email: String,
    #[serde(default)]
    pub password_hash: Option<String>,
    #[serde(default)]
    pub google_id: Option<String>,
    pub created_at: DateTime<Utc>,
    /// Saved [`PlayerTheme`] name. Kept as a string so an old or unknown value
    /// still loads; readers fall back to the default theme.
    #[serde(default = "default_theme")]
    pub theme: String,
}

pub fn default_theme() -> String {
    PlayerTheme::default().as_str().to_string()
}

/// Table look a player picks; saved on their profile (or in a cookie for guests).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerTheme {
    #[default]
    Velvet,
    Midnight,
    Crimson,
    Oasis,
}

impl PlayerTheme {
    pub const ALL: [PlayerTheme; 4] = [
        PlayerTheme::Velvet,
        PlayerTheme::Midnight,
        PlayerTheme::Crimson,
        PlayerTheme::Oasis,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PlayerTheme::Velvet => "velvet",
            PlayerTheme::Midnight => "midnight",
            PlayerTheme::Crimson => "crimson",
            PlayerTheme::Oasis => "oasis",
        }
    }

    pub fn from_str_opt(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.as_str() == name)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub _id: String,
    pub user_id: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatchMode {
    Pvp,
    Pvai,
}

impl MatchMode {
    pub fn as_str(self) -> &'static str {
        match self {
            MatchMode::Pvp => "pvp",
            MatchMode::Pvai => "pvai",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiDifficulty {
    Easy,
    Medium,
    Hard,
    Insane,
}

impl AiDifficulty {
    pub fn as_str(self) -> &'static str {
        match self {
            AiDifficulty::Easy => "easy",
            AiDifficulty::Medium => "medium",
            AiDifficulty::Hard => "hard",
            AiDifficulty::Insane => "insane",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatchStatus {
    Waiting,
    Active,
    Finished,
}

impl MatchStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            MatchStatus::Waiting => "waiting",
            MatchStatus::Active => "active",
            MatchStatus::Finished => "finished",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchDocument {
    pub _id: String,
    pub status: MatchStatus,
    /// User IDs by seat: index 0 is seat 0, index 1 is seat 1 (an "AI …" name in PvAI).
    pub players: Vec<String>,
    pub invite_code: String,
    pub state_json: String,
    pub updated_at: DateTime<Utc>,
    /// User ID (or AI name) of the winner once finished.
    pub winner: Option<String>,
    pub mode: MatchMode,
    pub ai_profile: Option<String>,
    /// Set once the result has been counted in both players' ratings.
    #[serde(default)]
    pub elo_applied: bool,
    /// Rating change by seat, once applied.
    #[serde(default)]
    pub elo_deltas: Option<[i32; 2]>,
    /// Ratings by seat: at the start of the match, then after it once applied.
    /// In PvAI, seat 1 holds the AI difficulty's fixed rating.
    #[serde(default)]
    pub player_elos: Option<[i32; 2]>,
}

/// Rating outcome of a finished match, saved on its document together with the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EloSettlement {
    pub deltas: [i32; 2],
    /// Ratings after the match.
    pub player_elos: [i32; 2],
}

/// One player's rating, keyed by user ID (registered or guest).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerRating {
    pub _id: String,
    /// Email local part for registered users, "Guest XXXX" for guests.
    pub display_name: String,
    pub elo: i32,
    pub games_played: u32,
    pub wins: u32,
    pub losses: u32,
    pub updated_at: DateTime<Utc>,
}

impl PlayerRating {
    /// The rating of someone who has not finished a match yet.
    pub fn unrated(user_id: &str, display_name: String) -> Self {
        Self {
            _id: user_id.to_string(),
            display_name,
            elo: DEFAULT_ELO,
            games_played: 0,
            wins: 0,
            losses: 0,
            updated_at: Utc::now(),
        }
    }
}

/// Leaderboard name: the email's local part, or "Guest" plus the ID's first characters.
pub fn rating_display_name(user_id: &str, email: Option<&str>) -> String {
    let local_part = email
        .and_then(|email| email.split('@').next())
        .filter(|local| !local.is_empty());
    match local_part {
        Some(local) => local.to_string(),
        None => {
            let tag: String = user_id
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .take(GUEST_TAG_LENGTH)
                .collect();
            format!("Guest {}", tag.to_ascii_uppercase())
        }
    }
}

impl MatchDocument {
    pub fn seat_of(&self, user_id: &str) -> Option<usize> {
        self.players.iter().position(|id| id == user_id)
    }

    /// Ratings to show by seat. Matches saved before ratings existed show the
    /// default rating for humans and the difficulty's rating for the AI.
    pub fn seat_ratings(&self) -> SeatRatings {
        let elos = self.player_elos.unwrap_or_else(|| {
            let second_seat = match self.mode {
                MatchMode::Pvp => DEFAULT_ELO,
                MatchMode::Pvai => ai_elo(self.ai_profile.as_deref()),
            };
            [DEFAULT_ELO, second_seat]
        });
        SeatRatings {
            elos,
            deltas: self.elo_deltas,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_serialize_as_lowercase_names() {
        for theme in PlayerTheme::ALL {
            let wire = serde_json::to_value(theme).unwrap();
            assert_eq!(wire, serde_json::json!(theme.as_str()));
        }
        assert_eq!(PlayerTheme::default(), PlayerTheme::Velvet);
        assert_eq!(default_theme(), "velvet");
    }

    #[test]
    fn themes_round_trip_through_their_names() {
        for theme in PlayerTheme::ALL {
            let parsed: PlayerTheme =
                serde_json::from_str(&format!("\"{}\"", theme.as_str())).unwrap();
            assert_eq!(parsed, theme);
            assert_eq!(PlayerTheme::from_str_opt(theme.as_str()), Some(theme));
        }
    }

    #[test]
    fn unknown_or_miscased_themes_are_rejected() {
        for bad in ["neon", "Velvet", "MIDNIGHT", "", " oasis"] {
            assert!(serde_json::from_value::<PlayerTheme>(serde_json::json!(bad)).is_err());
            assert_eq!(PlayerTheme::from_str_opt(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn users_saved_before_themes_existed_load_with_velvet() {
        let stored = serde_json::json!({
            "_id": "u1",
            "email": "a@b.c",
            "created_at": "2026-01-01T00:00:00Z",
        });
        let user: User = serde_json::from_value(stored).unwrap();
        assert_eq!(user.theme, "velvet");
    }

    #[test]
    fn matches_saved_before_ratings_existed_load_as_unrated() {
        let stored = serde_json::json!({
            "_id": "m1",
            "status": "finished",
            "players": ["u1", "u2"],
            "invite_code": "ABC123",
            "state_json": "{}",
            "updated_at": "2026-01-01T00:00:00Z",
            "winner": "u1",
            "mode": "pvp",
            "ai_profile": null,
        });
        let match_doc: MatchDocument = serde_json::from_value(stored).unwrap();
        assert!(!match_doc.elo_applied);
        assert_eq!(match_doc.elo_deltas, None);
        assert_eq!(match_doc.player_elos, None);
        assert_eq!(match_doc.seat_ratings(), SeatRatings::unrated());
    }

    #[test]
    fn unrated_pvai_match_shows_the_ai_difficulty_rating() {
        let stored = serde_json::json!({
            "_id": "m2",
            "status": "active",
            "players": ["u1", "AI Dune"],
            "invite_code": "XYZ789",
            "state_json": "{}",
            "updated_at": "2026-01-01T00:00:00Z",
            "winner": null,
            "mode": "pvai",
            "ai_profile": "hard",
        });
        let match_doc: MatchDocument = serde_json::from_value(stored).unwrap();
        assert_eq!(match_doc.seat_ratings().elos, [DEFAULT_ELO, 1400]);
    }

    #[test]
    fn registered_players_are_named_by_their_email_local_part() {
        let name = rating_display_name("3f2a-uuid", Some("layla.k@example.com"));
        assert_eq!(name, "layla.k");
    }

    #[test]
    fn guests_are_named_by_the_start_of_their_id() {
        let name = rating_display_name("3f2a9c1e-0000-4000-8000-000000000000", None);
        assert_eq!(name, "Guest 3F2A");
        assert_eq!(rating_display_name("ab-cd-ef", Some("")), "Guest ABCD");
    }

    #[test]
    fn unrated_players_start_at_the_default_rating() {
        let rating = PlayerRating::unrated("u1", "Guest U1".into());
        assert_eq!(rating.elo, DEFAULT_ELO);
        assert_eq!((rating.games_played, rating.wins, rating.losses), (0, 0, 0));
    }
}
