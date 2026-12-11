use crate::app::state::AppConfig;
use crate::infra::models::{
    default_theme, rating_display_name, EloSettlement, MatchDocument, MatchStatus, PlayerRating,
    PlayerTheme, Session, User,
};
use chrono::{Duration, Utc};
use futures::TryStreamExt;
use mongodb::bson::{doc, to_bson, Bson, Document};
use mongodb::error::{ErrorKind, WriteFailure};
use mongodb::options::{
    ClientOptions, FindOneAndUpdateOptions, FindOptions, IndexOptions, ReturnDocument,
};
use mongodb::{Client, Collection, Database, IndexModel};
use thiserror::Error;
use uuid::Uuid;

/// How long a login session lasts.
pub const SESSION_TTL_DAYS: i64 = 7;

/// MongoDB's error code for a unique-index violation.
const DUPLICATE_KEY_CODE: i32 = 11000;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("record already exists")]
    Duplicate,
    #[error("database error: {0}")]
    Mongo(#[from] mongodb::error::Error),
    #[error("bson encoding error: {0}")]
    Bson(#[from] mongodb::bson::ser::Error),
    #[error("upsert of {0} returned no document")]
    UpsertReturnedNothing(String),
}

impl DbError {
    /// Like `From`, but maps unique-index violations to [`DbError::Duplicate`].
    fn from_write(err: mongodb::error::Error) -> Self {
        let is_duplicate = matches!(
            err.kind.as_ref(),
            ErrorKind::Write(WriteFailure::WriteError(e)) if e.code == DUPLICATE_KEY_CODE
        );
        if is_duplicate {
            DbError::Duplicate
        } else {
            DbError::Mongo(err)
        }
    }
}

#[derive(Debug, Error)]
pub enum GoogleLinkError {
    #[error("Google did not return an email address")]
    MissingEmail,
    #[error("Google email address is not verified")]
    UnverifiedEmail,
    #[error("an account with this email already exists")]
    EmailTaken,
    #[error(transparent)]
    Db(#[from] DbError),
}

#[derive(Clone)]
pub struct MongoRepo {
    pub db: Database,
    pub users: Collection<User>,
    pub sessions: Collection<Session>,
    pub matches: Collection<MatchDocument>,
    pub ratings: Collection<PlayerRating>,
}

/// chrono timestamps are stored as RFC 3339 strings, which are fixed-width down
/// to the second, so string comparison orders them correctly for expiry checks.
fn timestamp_now() -> Result<Bson, DbError> {
    Ok(to_bson(&Utc::now())?)
}

fn index(keys: Document, options: Option<IndexOptions>) -> IndexModel {
    IndexModel::builder().keys(keys).options(options).build()
}

fn unique() -> IndexOptions {
    IndexOptions::builder().unique(true).build()
}

/// Best first; among equal ratings, the more experienced player ranks higher.
fn leaderboard_order() -> Document {
    doc! { "elo": -1, "games_played": -1 }
}

/// Only players who have finished a match appear on the leaderboard.
fn ranked_players() -> Document {
    doc! { "games_played": { "$gte": 1 } }
}

impl MongoRepo {
    pub async fn connect(config: &AppConfig) -> anyhow::Result<Self> {
        let mut client_options = ClientOptions::parse(&config.mongo_uri).await?;
        client_options.app_name = Some("tonj".to_string());
        let client = Client::with_options(client_options)?;
        let repo = Self::from_database(client.database(&config.mongo_db));
        repo.ensure_indexes().await?;
        Ok(repo)
    }

    /// Collections over `db`, without touching the server (the driver connects lazily).
    pub fn from_database(db: Database) -> Self {
        Self {
            users: db.collection::<User>("users"),
            sessions: db.collection::<Session>("sessions"),
            matches: db.collection::<MatchDocument>("matches"),
            ratings: db.collection::<PlayerRating>("ratings"),
            db,
        }
    }

    async fn ensure_indexes(&self) -> Result<(), DbError> {
        // Partial rather than sparse: users without Google have `google_id: null`,
        // which a sparse index would still index (and reject as duplicates).
        let google_id_options = IndexOptions::builder()
            .unique(true)
            .partial_filter_expression(doc! { "google_id": { "$type": "string" } })
            .build();
        let user_indexes = vec![
            index(doc! { "email": 1 }, Some(unique())),
            index(doc! { "google_id": 1 }, Some(google_id_options)),
        ];
        self.users.create_indexes(user_indexes, None).await?;
        let match_indexes = vec![
            index(doc! { "invite_code": 1 }, Some(unique())),
            index(doc! { "players": 1 }, None),
        ];
        self.matches.create_indexes(match_indexes, None).await?;
        self.sessions
            .create_index(index(doc! { "expires_at": 1 }, None), None)
            .await?;
        self.ratings
            .create_index(index(leaderboard_order(), None), None)
            .await?;
        Ok(())
    }

    pub async fn ping(&self) -> Result<(), DbError> {
        self.db.run_command(doc! { "ping": 1 }, None).await?;
        Ok(())
    }

    /// Insert a password user. `email` must already be normalized.
    pub async fn create_user(&self, email: &str, password_hash: &str) -> Result<User, DbError> {
        let user = User {
            _id: Uuid::new_v4().to_string(),
            email: email.to_string(),
            password_hash: Some(password_hash.to_string()),
            google_id: None,
            created_at: Utc::now(),
            theme: default_theme(),
        };
        self.users
            .insert_one(&user, None)
            .await
            .map_err(DbError::from_write)?;
        Ok(user)
    }

    pub async fn find_user_by_id(&self, user_id: &str) -> Result<Option<User>, DbError> {
        Ok(self.users.find_one(doc! { "_id": user_id }, None).await?)
    }

    pub async fn update_user_theme(
        &self,
        user_id: &str,
        theme: PlayerTheme,
    ) -> Result<(), DbError> {
        self.users
            .update_one(
                doc! { "_id": user_id },
                doc! { "$set": { "theme": theme.as_str() } },
                None,
            )
            .await?;
        Ok(())
    }

    pub async fn find_user_by_email(&self, email: &str) -> Result<Option<User>, DbError> {
        Ok(self.users.find_one(doc! { "email": email }, None).await?)
    }

    pub async fn find_user_by_google_id(&self, google_id: &str) -> Result<Option<User>, DbError> {
        Ok(self
            .users
            .find_one(doc! { "google_id": google_id }, None)
            .await?)
    }

    /// Resolve a Google sign-in to a user: by Google ID first, then by email.
    /// An existing account is only linked when Google vouches for the email and
    /// the account has neither a password nor another Google identity, so a
    /// Google login can never take over a password account.
    pub async fn create_or_update_google_user(
        &self,
        google_id: &str,
        email: Option<&str>,
        email_verified: Option<bool>,
    ) -> Result<User, GoogleLinkError> {
        if let Some(user) = self.find_user_by_google_id(google_id).await? {
            return Ok(user);
        }
        let email = email
            .map(|e| e.trim().to_lowercase())
            .filter(|e| !e.is_empty())
            .ok_or(GoogleLinkError::MissingEmail)?;
        if email_verified != Some(true) {
            return Err(GoogleLinkError::UnverifiedEmail);
        }
        match self.find_user_by_email(&email).await? {
            Some(user) => self.link_google_id(user, google_id).await,
            None => self.create_google_user(google_id, email).await,
        }
    }

    async fn link_google_id(
        &self,
        mut user: User,
        google_id: &str,
    ) -> Result<User, GoogleLinkError> {
        if user.google_id.is_some() || user.password_hash.is_some() {
            return Err(GoogleLinkError::EmailTaken);
        }
        // Filter repeats the checks so a concurrent link can't be overwritten.
        let filter =
            doc! { "_id": &user._id, "google_id": Bson::Null, "password_hash": Bson::Null };
        let result = self
            .users
            .update_one(filter, doc! { "$set": { "google_id": google_id } }, None)
            .await
            .map_err(DbError::from_write)?;
        if result.modified_count == 0 {
            return Err(GoogleLinkError::EmailTaken);
        }
        user.google_id = Some(google_id.to_string());
        Ok(user)
    }

    async fn create_google_user(
        &self,
        google_id: &str,
        email: String,
    ) -> Result<User, GoogleLinkError> {
        let user = User {
            _id: Uuid::new_v4().to_string(),
            email,
            password_hash: None,
            google_id: Some(google_id.to_string()),
            created_at: Utc::now(),
            theme: default_theme(),
        };
        match self
            .users
            .insert_one(&user, None)
            .await
            .map_err(DbError::from_write)
        {
            Ok(_) => Ok(user),
            Err(DbError::Duplicate) => Err(GoogleLinkError::EmailTaken),
            Err(other) => Err(other.into()),
        }
    }

    pub async fn create_session(&self, user_id: String) -> Result<Session, DbError> {
        let session = Session {
            _id: Uuid::new_v4().to_string(),
            user_id,
            expires_at: Utc::now() + Duration::days(SESSION_TTL_DAYS),
        };
        self.sessions.insert_one(&session, None).await?;
        Ok(session)
    }

    pub async fn get_session(&self, session_id: &str) -> Result<Option<Session>, DbError> {
        Ok(self
            .sessions
            .find_one(doc! { "_id": session_id }, None)
            .await?)
    }

    pub async fn delete_session(&self, session_id: &str) -> Result<(), DbError> {
        self.sessions
            .delete_one(doc! { "_id": session_id }, None)
            .await?;
        Ok(())
    }

    /// Remove sessions past their expiry; returns how many were deleted.
    pub async fn delete_expired_sessions(&self) -> Result<u64, DbError> {
        let filter = doc! { "expires_at": { "$lt": timestamp_now()? } };
        let result = self.sessions.delete_many(filter, None).await?;
        Ok(result.deleted_count)
    }

    pub async fn insert_match(&self, match_doc: &MatchDocument) -> Result<(), DbError> {
        self.matches
            .insert_one(match_doc, None)
            .await
            .map_err(DbError::from_write)?;
        Ok(())
    }

    /// Persist game progress without touching the seat list. A rating
    /// settlement is written in the same update as the result it belongs to.
    pub async fn update_match_progress(
        &self,
        match_id: &str,
        status: MatchStatus,
        state_json: &str,
        winner: Option<&str>,
        elo: Option<&EloSettlement>,
    ) -> Result<(), DbError> {
        let mut fields = doc! {
            "status": status.as_str(),
            "state_json": state_json,
            "winner": winner,
            "updated_at": timestamp_now()?,
        };
        if let Some(settlement) = elo {
            fields.insert("elo_applied", true);
            fields.insert("elo_deltas", settlement.deltas.to_vec());
            fields.insert("player_elos", settlement.player_elos.to_vec());
        }
        self.matches
            .update_one(doc! { "_id": match_id }, doc! { "$set": fields }, None)
            .await?;
        Ok(())
    }

    /// Atomically take the empty second seat of a waiting match. Returns the
    /// updated match, or `None` if no waiting match with a free seat (that
    /// `user_id` doesn't already hold) has this invite code.
    pub async fn claim_second_seat(
        &self,
        invite_code: &str,
        user_id: &str,
        updated_state_json: &str,
        player_elos: [i32; 2],
    ) -> Result<Option<MatchDocument>, DbError> {
        let filter = doc! {
            "invite_code": invite_code,
            "status": MatchStatus::Waiting.as_str(),
            "players.0": { "$exists": true },
            "players.1": { "$exists": false },
            "players": { "$ne": user_id },
        };
        let update = doc! {
            "$push": { "players": user_id },
            "$set": {
                "status": MatchStatus::Active.as_str(),
                "state_json": updated_state_json,
                "player_elos": player_elos.to_vec(),
                "updated_at": timestamp_now()?,
            },
        };
        let options = FindOneAndUpdateOptions::builder()
            .return_document(ReturnDocument::After)
            .build();
        Ok(self
            .matches
            .find_one_and_update(filter, update, options)
            .await?)
    }

    pub async fn get_match(&self, match_id: &str) -> Result<Option<MatchDocument>, DbError> {
        Ok(self
            .matches
            .find_one(doc! { "_id": match_id }, None)
            .await?)
    }

    pub async fn list_matches_for_user(
        &self,
        user_id: &str,
    ) -> Result<Vec<MatchDocument>, DbError> {
        let cursor = self.matches.find(doc! { "players": user_id }, None).await?;
        Ok(cursor.try_collect().await?)
    }

    pub async fn find_match_by_invite(&self, code: &str) -> Result<Option<MatchDocument>, DbError> {
        Ok(self
            .matches
            .find_one(doc! { "invite_code": code }, None)
            .await?)
    }

    /// The user's leaderboard name, from their account email when they have one.
    pub async fn display_name_for(&self, user_id: &str) -> Result<String, DbError> {
        let user = self.find_user_by_id(user_id).await?;
        let email = user.as_ref().map(|user| user.email.as_str());
        Ok(rating_display_name(user_id, email))
    }

    /// The user's rating; players who never finished a match get the default
    /// rating, without anything being written.
    pub async fn get_rating(&self, user_id: &str) -> Result<PlayerRating, DbError> {
        if let Some(rating) = self.ratings.find_one(doc! { "_id": user_id }, None).await? {
            return Ok(rating);
        }
        let display_name = self.display_name_for(user_id).await?;
        Ok(PlayerRating::unrated(user_id, display_name))
    }

    /// Count one finished match towards the user's record and set their new rating,
    /// creating the record on their first match. One atomic update.
    pub async fn record_match_rating(
        &self,
        user_id: &str,
        display_name: &str,
        new_elo: i32,
        won: bool,
    ) -> Result<PlayerRating, DbError> {
        let (wins, losses) = if won { (1, 0) } else { (0, 1) };
        let update = doc! {
            "$set": {
                "elo": new_elo,
                "display_name": display_name,
                "updated_at": timestamp_now()?,
            },
            "$inc": { "games_played": 1, "wins": wins, "losses": losses },
        };
        let options = FindOneAndUpdateOptions::builder()
            .upsert(true)
            .return_document(ReturnDocument::After)
            .build();
        self.ratings
            .find_one_and_update(doc! { "_id": user_id }, update, options)
            .await?
            .ok_or_else(|| DbError::UpsertReturnedNothing(format!("rating {user_id}")))
    }

    /// The best `limit` players who have finished at least one match.
    pub async fn top_ratings(&self, limit: i64) -> Result<Vec<PlayerRating>, DbError> {
        let options = FindOptions::builder()
            .sort(leaderboard_order())
            .limit(limit)
            .build();
        let cursor = self.ratings.find(ranked_players(), options).await?;
        Ok(cursor.try_collect().await?)
    }

    /// Leaderboard position of a rating: one plus the number of ranked players
    /// ahead of it in [`leaderboard_order`]. Exact ties share a position.
    pub async fn rank_of_rating(&self, elo: i32, games_played: u32) -> Result<u64, DbError> {
        let mut filter = ranked_players();
        filter.insert(
            "$or",
            vec![
                doc! { "elo": { "$gt": elo } },
                doc! { "elo": elo, "games_played": { "$gt": games_played } },
            ],
        );
        let ahead = self.ratings.count_documents(filter, None).await?;
        Ok(ahead + 1)
    }
}

/// Against a real MongoDB: `TONJ_TEST_MONGO_URI=mongodb://127.0.0.1:27017 cargo test -- --ignored`.
/// Each run uses its own throwaway database and drops it afterwards.
#[cfg(test)]
mod mongo_tests {
    use super::*;
    use crate::domain::elo::DEFAULT_ELO;
    use crate::infra::models::MatchMode;

    async fn scratch_repo() -> MongoRepo {
        let uri = std::env::var("TONJ_TEST_MONGO_URI").expect("TONJ_TEST_MONGO_URI is set");
        let client = Client::with_options(ClientOptions::parse(&uri).await.unwrap()).unwrap();
        let name = format!("tonj_test_{}", Uuid::new_v4().simple());
        let repo = MongoRepo::from_database(client.database(&name));
        repo.ensure_indexes().await.unwrap();
        repo
    }

    fn waiting_match(host: &str) -> MatchDocument {
        MatchDocument {
            _id: Uuid::new_v4().to_string(),
            status: MatchStatus::Waiting,
            players: vec![host.to_string()],
            invite_code: Uuid::new_v4().simple().to_string(),
            state_json: "{}".to_string(),
            updated_at: Utc::now(),
            winner: None,
            mode: MatchMode::Pvp,
            ai_profile: None,
            elo_applied: false,
            elo_deltas: None,
            player_elos: Some([1250, DEFAULT_ELO]),
        }
    }

    #[tokio::test]
    #[ignore = "needs MongoDB at TONJ_TEST_MONGO_URI"]
    async fn ratings_round_trip_through_mongodb() {
        let repo = scratch_repo().await;
        let user = repo.create_user("layla@example.com", "hash").await.unwrap();

        let unrated = repo.get_rating(&user._id).await.unwrap();
        assert_eq!((unrated.elo, unrated.games_played), (DEFAULT_ELO, 0));
        assert_eq!(unrated.display_name, "layla");
        assert_eq!(repo.ratings.count_documents(None, None).await.unwrap(), 0);

        repo.record_match_rating(&user._id, "layla", 1220, true)
            .await
            .unwrap();
        let after_two = repo
            .record_match_rating(&user._id, "layla", 1201, false)
            .await
            .unwrap();
        assert_eq!(after_two.elo, 1201);
        assert_eq!(
            (after_two.games_played, after_two.wins, after_two.losses),
            (2, 1, 1)
        );
        assert_eq!(repo.get_rating(&user._id).await.unwrap(), after_two);

        repo.record_match_rating("guest-a", "Guest A", 1400, true)
            .await
            .unwrap();
        repo.record_match_rating("guest-b", "Guest B", 1201, true)
            .await
            .unwrap();
        let top: Vec<String> = repo
            .top_ratings(10)
            .await
            .unwrap()
            .into_iter()
            .map(|rating| rating._id)
            .collect();
        assert_eq!(
            top,
            vec!["guest-a".to_string(), user._id.clone(), "guest-b".into()]
        );
        assert_eq!(repo.rank_of_rating(1400, 1).await.unwrap(), 1);
        assert_eq!(repo.rank_of_rating(1201, 2).await.unwrap(), 2);
        assert_eq!(repo.rank_of_rating(1201, 1).await.unwrap(), 3);

        repo.db.drop(None).await.unwrap();
    }

    #[tokio::test]
    #[ignore = "needs MongoDB at TONJ_TEST_MONGO_URI"]
    async fn match_ratings_round_trip_through_mongodb() {
        let repo = scratch_repo().await;
        let waiting = waiting_match("host");
        repo.insert_match(&waiting).await.unwrap();

        let joined = repo
            .claim_second_seat(&waiting.invite_code, "joiner", "{}", [1250, 1310])
            .await
            .unwrap()
            .expect("seat claimed");
        assert_eq!(joined.player_elos, Some([1250, 1310]));
        assert!(!joined.elo_applied);

        let settlement = EloSettlement {
            deltas: [-14, 14],
            player_elos: [1236, 1324],
        };
        repo.update_match_progress(
            &waiting._id,
            MatchStatus::Finished,
            "{}",
            Some("joiner"),
            Some(&settlement),
        )
        .await
        .unwrap();
        let finished = repo.get_match(&waiting._id).await.unwrap().unwrap();
        assert!(finished.elo_applied);
        assert_eq!(finished.elo_deltas, Some([-14, 14]));
        assert_eq!(finished.player_elos, Some([1236, 1324]));

        repo.db.drop(None).await.unwrap();
    }
}
