use crate::app::state::AppConfig;
use crate::infra::models::{MatchDocument, MatchStatus, Session, User};
use chrono::{Duration, Utc};
use futures::TryStreamExt;
use mongodb::bson::{doc, to_bson, Bson, Document};
use mongodb::error::{ErrorKind, WriteFailure};
use mongodb::options::{ClientOptions, FindOneAndUpdateOptions, IndexOptions, ReturnDocument};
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

impl MongoRepo {
    pub async fn connect(config: &AppConfig) -> anyhow::Result<Self> {
        let mut client_options = ClientOptions::parse(&config.mongo_uri).await?;
        client_options.app_name = Some("tonj".to_string());
        let client = Client::with_options(client_options)?;
        let db = client.database(&config.mongo_db);
        let repo = Self {
            users: db.collection::<User>("users"),
            sessions: db.collection::<Session>("sessions"),
            matches: db.collection::<MatchDocument>("matches"),
            db,
        };
        repo.ensure_indexes().await?;
        Ok(repo)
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

    /// Persist game progress without touching the seat list.
    pub async fn update_match_progress(
        &self,
        match_id: &str,
        status: MatchStatus,
        state_json: &str,
        winner: Option<&str>,
    ) -> Result<(), DbError> {
        let update = doc! { "$set": {
            "status": status.as_str(),
            "state_json": state_json,
            "winner": winner,
            "updated_at": timestamp_now()?,
        } };
        self.matches
            .update_one(doc! { "_id": match_id }, update, None)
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
}
