use crate::infra::models::{MatchDocument, Session, User};
use crate::app::state::AppConfig;
use chrono::{Duration, Utc};
use futures::TryStreamExt;
use mongodb::bson::doc;
use mongodb::{options::ClientOptions, Client, Collection, Database};
use uuid::Uuid;

#[derive(Clone)]
pub struct MongoRepo {
    pub db: Database,
    pub users: Collection<User>,
    pub sessions: Collection<Session>,
    pub matches: Collection<MatchDocument>,
}

impl MongoRepo {
    pub async fn connect(config: &AppConfig) -> anyhow::Result<Self> {
        let mut client_options = ClientOptions::parse(&config.mongo_uri).await?;
        client_options.app_name = Some("tonj".to_string());
        let client = Client::with_options(client_options)?;
        let db = client.database(&config.mongo_db);
        let users = db.collection::<User>("users");
        let sessions = db.collection::<Session>("sessions");
        let matches = db.collection::<MatchDocument>("matches");
        Ok(Self {
            db,
            users,
            sessions,
            matches,
        })
    }

    pub async fn create_user(&self, email: &str, password_hash: &str) -> anyhow::Result<User> {
        let user = User {
            _id: Uuid::new_v4().to_string(),
            email: email.to_lowercase(),
            password_hash: Some(password_hash.to_string()),
            google_id: None,
            created_at: Utc::now(),
        };
        self.users.insert_one(&user, None).await?;
        Ok(user)
    }

    pub async fn find_user_by_email(&self, email: &str) -> anyhow::Result<Option<User>> {
        let user = self
            .users
            .find_one(doc! { "email": email.to_lowercase() }, None)
            .await?;
        Ok(user)
    }

    pub async fn find_user_by_google_id(&self, google_id: &str) -> anyhow::Result<Option<User>> {
        let user = self
            .users
            .find_one(doc! { "google_id": google_id }, None)
            .await?;
        Ok(user)
    }

    /// Create or link a user by Google ID. If email exists, link google_id; else create new user.
    pub async fn create_or_update_google_user(
        &self,
        google_id: &str,
        email: &str,
    ) -> anyhow::Result<User> {
        let email_lower = email.to_lowercase();
        if let Some(mut user) = self.find_user_by_email(&email_lower).await? {
            if user.google_id.is_none() {
                self.users
                    .update_one(
                        doc! { "_id": &user._id },
                        doc! { "$set": { "google_id": google_id } },
                        None,
                    )
                    .await?;
                user.google_id = Some(google_id.to_string());
            }
            return Ok(user);
        }
        if let Some(user) = self.find_user_by_google_id(google_id).await? {
            return Ok(user);
        }
        let user = User {
            _id: Uuid::new_v4().to_string(),
            email: email_lower,
            password_hash: None,
            google_id: Some(google_id.to_string()),
            created_at: Utc::now(),
        };
        self.users.insert_one(&user, None).await?;
        Ok(user)
    }

    pub async fn create_session(&self, user_id: String) -> anyhow::Result<Session> {
        let session = Session {
            _id: Uuid::new_v4().to_string(),
            user_id,
            expires_at: Utc::now() + Duration::days(7),
        };
        self.sessions.insert_one(&session, None).await?;
        Ok(session)
    }

    pub async fn get_session(&self, session_id: &str) -> anyhow::Result<Option<Session>> {
        Ok(self
            .sessions
            .find_one(doc! { "_id": session_id }, None)
            .await?)
    }

    pub async fn delete_session(&self, session_id: &str) -> anyhow::Result<()> {
        self.sessions
            .delete_one(doc! { "_id": session_id }, None)
            .await?;
        Ok(())
    }

    pub async fn save_match(&self, doc: &MatchDocument) -> anyhow::Result<()> {
        self.matches
            .replace_one(
                doc! { "_id": doc._id.to_string() },
                doc,
                mongodb::options::ReplaceOptions::builder()
                    .upsert(true)
                    .build(),
            )
            .await?;
        Ok(())
    }

    pub async fn get_match(&self, match_id: &str) -> anyhow::Result<Option<MatchDocument>> {
        Ok(self
            .matches
            .find_one(doc! { "_id": match_id }, None)
            .await?)
    }

    pub async fn list_matches_for_user(
        &self,
        user_id: &str,
    ) -> anyhow::Result<Vec<MatchDocument>> {
        let mut cursor = self.matches.find(doc! { "players": user_id }, None).await?;
        let mut out = Vec::new();
        while let Some(doc) = cursor.try_next().await? {
            out.push(doc);
        }
        Ok(out)
    }

    pub async fn find_match_by_invite(&self, code: &str) -> anyhow::Result<Option<MatchDocument>> {
        Ok(self
            .matches
            .find_one(doc! { "invite_code": code }, None)
            .await?)
    }
}

pub fn parse_session_cookie(cookie: &str) -> Option<String> {
    if cookie.is_empty() {
        None
    } else {
        Some(cookie.to_string())
    }
}

pub fn session_cookie_value(session_id: &str) -> String {
    session_id.to_string()
}
