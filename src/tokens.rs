//! API tokens (api_tokens table) and explicit-only PII scope enforcement.

use std::fmt::Write as _;

use laravel::db::{self, Values, col};
use laravel::http::Request;
use serde::Serialize;
use sha2::{Digest, Sha256};

use entity::DynamicRow;

/// Default scopes granted to a token created with an empty scope list (never includes PII scopes).
pub const DEFAULT_AGENT_SCOPES: &[&str] = &["collections:read", "collections:write"];

/// Explicit-only scopes (PII / privileged) — must be named explicitly on the token.
pub const EXPLICIT_SCOPES: &[&str] = &["orders:read", "users:read", "tokens:write"];

/// Collections that contain PII and require an explicit scope instead of default agent scopes.
pub fn required_scope_for_collection(collection: &str, write: bool) -> &'static str {
    match collection {
        "orders" | "orderItems" | "order_items" => {
            if write {
                "orders:write"
            } else {
                "orders:read"
            }
        }
        "leads" => {
            if write {
                "leads:write"
            } else {
                "leads:read"
            }
        }
        _ => {
            if write {
                "collections:write"
            } else {
                "collections:read"
            }
        }
    }
}

/// An authenticated API token (never carries the raw secret).
#[derive(Debug, Clone, Serialize)]
pub struct ApiToken {
    pub id: String,
    pub name: String,
    pub scopes: Vec<String>,
    pub user_id: Option<String>,
    pub created_at: String,
}

impl ApiToken {
    /// Check if this token carries needed. Explicit-only scopes are never implied by empty scopes.
    pub fn has_scope(&self, needed: &str) -> bool {
        if self.scopes.is_empty() {
            return DEFAULT_AGENT_SCOPES.contains(&needed);
        }
        self.scopes.iter().any(|s| s == needed)
    }
}

/// Hash a raw bearer token with SHA-256 hex.
pub fn hash_token(raw: &str) -> String {
    let digest = Sha256::digest(raw.as_bytes());
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn random_token() -> Result<String, String> {
    let mut buf = [0u8; 24];
    getrandom::fill(&mut buf).map_err(|e| format!("rng failed: {e}"))?;
    let mut out = String::from("ent_");
    for b in buf {
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

/// Create a new API token in api_tokens. Returns (ApiToken, raw_plaintext_token).
pub async fn create_token(
    name: &str,
    scopes: &[String],
    user_id: Option<String>,
) -> laravel::Result<(ApiToken, String)> {
    let raw = random_token().map_err(laravel::Error::msg)?;
    let token_hash = hash_token(&raw);
    let id = entity::new_ulid();
    let now = entity::now_utc();
    let cleaned: Vec<String> = scopes
        .iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    let scopes_str = cleaned.join(",");

    let mut vals = Values::new()
        .set("id", id.clone())
        .set("name", name.to_owned())
        .set("token_hash", token_hash)
        .set("scopes", scopes_str)
        .set("created_at", now.clone());
    if let Some(ref uid) = user_id {
        vals = vals.set("user_id", uid.clone());
    }
    db::table("api_tokens").insert(vals).await?;

    Ok((
        ApiToken {
            id,
            name: name.to_owned(),
            scopes: cleaned,
            user_id,
            created_at: now,
        },
        raw,
    ))
}

/// Delete a token by ID.
pub async fn delete_token(id: &str) -> laravel::Result<bool> {
    let n = db::table("api_tokens")
        .filter(col("id").eq(id.to_owned()))
        .delete()
        .await?;
    Ok(n > 0)
}

/// Authenticate a request's Authorization: Bearer <token> header.
pub async fn authenticate_bearer(req: &Request) -> laravel::Result<Option<ApiToken>> {
    let Some(header) = req.header("authorization") else {
        return Ok(None);
    };
    let Some(raw) = header
        .strip_prefix("Bearer ")
        .or_else(|| header.strip_prefix("bearer "))
    else {
        return Ok(None);
    };
    let hashed = hash_token(raw.trim());
    let row: Option<DynamicRow> = db::table("api_tokens")
        .filter(col("token_hash").eq(hashed))
        .first()
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let id = row
        .0
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    let name = row
        .0
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    let scopes_raw = row
        .0
        .get("scopes")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let scopes: Vec<String> = scopes_raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let user_id = row
        .0
        .get("user_id")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let created_at = row
        .0
        .get("created_at")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();

    let _ = db::table("api_tokens")
        .filter(col("id").eq(id.clone()))
        .update(Values::new().set("last_used_at", entity::now_utc()))
        .await;

    Ok(Some(ApiToken {
        id,
        name,
        scopes,
        user_id,
        created_at,
    }))
}
