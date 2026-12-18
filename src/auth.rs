//! Unified users authentication and session helpers (shared schema with Go).

use laravel::db::{self, Values, col};
use laravel::prelude::*;
use serde::Serialize;

use entity::DynamicRow;

/// Session key storing the authenticated user's ULID.
pub const SESSION_KEY: &str = "auth.user_id";

/// Default development password (never accepted when APP_ENV=production).
pub const DEFAULT_PASSWORD: &str = "password";

/// A user from the unified users table. Never exposes password_hash.
#[derive(Debug, Clone, Serialize)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: String,
    pub role: String,
    pub provider: String,
    pub external_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl User {
    fn from_row(row: &DynamicRow) -> Option<Self> {
        let get = |k: &str| row.0.get(k).and_then(|v| v.as_str()).map(str::to_owned);
        Some(Self {
            id: get("id")?,
            email: get("email").unwrap_or_default(),
            name: get("name").unwrap_or_default(),
            role: get("role").unwrap_or_else(|| "editor".into()),
            provider: get("provider").unwrap_or_else(|| "local".into()),
            external_id: get("external_id"),
            created_at: get("created_at").unwrap_or_default(),
            updated_at: get("updated_at").unwrap_or_default(),
        })
    }

    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }

    pub async fn find(id: &str) -> laravel::Result<Option<Self>> {
        let row: Option<DynamicRow> = db::table("users")
            .select([
                "id",
                "email",
                "name",
                "role",
                "provider",
                "external_id",
                "created_at",
                "updated_at",
            ])
            .filter(col("id").eq(id.to_owned()))
            .first()
            .await?;
        Ok(row.as_ref().and_then(Self::from_row))
    }

    pub async fn list_all() -> laravel::Result<Vec<Self>> {
        let rows: Vec<DynamicRow> = db::table("users")
            .select([
                "id",
                "email",
                "name",
                "role",
                "provider",
                "external_id",
                "created_at",
                "updated_at",
            ])
            .order_by("created_at")
            .get()
            .await?;
        Ok(rows.iter().filter_map(Self::from_row).collect())
    }

    pub async fn find_by_email(email: &str) -> laravel::Result<Option<(Self, Option<String>)>> {
        let row: Option<DynamicRow> = db::table("users")
            .filter(col("email").eq(email.to_lowercase()))
            .first()
            .await?;
        Ok(row.and_then(|r| {
            let hash = r
                .0
                .get("password_hash")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            Self::from_row(&r).map(|u| (u, hash))
        }))
    }
}

/// Read the currently signed-in user from the session.
pub async fn current_user(session: &Session) -> laravel::Result<Option<User>> {
    match session.get::<String>(SESSION_KEY) {
        Some(id) => User::find(&id).await,
        None => Ok(None),
    }
}

/// Verify email + password against users (rejects default password in production).
pub async fn verify_credentials(email: &str, password: &str) -> laravel::Result<Option<User>> {
    let prod = std::env::var("APP_ENV").is_ok_and(|e| e.eq_ignore_ascii_case("production"));
    if prod && password == DEFAULT_PASSWORD {
        return Ok(None);
    }
    let Some((user, Some(hash))) = User::find_by_email(email).await? else {
        return Ok(None);
    };
    if laravel::hash::check(password, &hash).await {
        Ok(Some(user))
    } else {
        Ok(None)
    }
}

/// Create or update a local user in users.
pub async fn upsert_local_user(
    email: &str,
    name: &str,
    password: &str,
    role: &str,
) -> laravel::Result<String> {
    let hash = laravel::hash::make(password).await?;
    let hash_str = hash.as_str().to_owned();
    let email_lc = email.to_lowercase();
    let now = entity::now_utc();
    if let Some((existing, _)) = User::find_by_email(&email_lc).await? {
        db::table("users")
            .filter(col("id").eq(existing.id.clone()))
            .update(
                Values::new()
                    .set("name", name.to_owned())
                    .set("role", role.to_owned())
                    .set("password_hash", hash_str)
                    .set("updated_at", now),
            )
            .await?;
        return Ok(existing.id);
    }
    let id = entity::new_ulid();
    db::table("users")
        .insert(
            Values::new()
                .set("id", id.clone())
                .set("email", email_lc)
                .set("name", name.to_owned())
                .set("role", role.to_owned())
                .set("provider", "local".to_owned())
                .set("password_hash", hash_str)
                .set("created_at", now.clone())
                .set("updated_at", now),
        )
        .await?;
    Ok(id)
}
