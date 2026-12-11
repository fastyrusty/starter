//! API tokens: `bty_` + a 10-char lookup prefix + `_` + a 40-char secret. Only the SHA-256 of
//! the secret is stored; the secret is shown once, by `managed:token-create`.

use admin::Row;
use admin::util::{new_id, now};
use laravel::console::{Console, clap};
use laravel::db::{self, col, values};
use laravel::time::{Dates, ToSpan};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::adapter::text;

/// The token scopes. A `:write` scope implies the `:read` scope of the same resource.
#[cfg(not(feature = "commerce"))]
pub const SCOPES: &[&str] = &[
    "entries:read",
    "entries:write",
    "terms:read",
    "terms:write",
    "comments:read",
    "comments:write",
    "menus:read",
    "menus:write",
    "settings:read",
    "settings:write",
    "media:write",
    "graph:read",
    "revisions:read",
    "types:read",
    "types:write",
    "users:read",
    "tokens:write",
];

/// The token scopes with the commerce feature: `orders:read` (orders, customer emails) too.
#[cfg(feature = "commerce")]
pub const SCOPES: &[&str] = &[
    "entries:read",
    "entries:write",
    "terms:read",
    "terms:write",
    "comments:read",
    "comments:write",
    "menus:read",
    "menus:write",
    "settings:read",
    "settings:write",
    "media:write",
    "graph:read",
    "revisions:read",
    "types:read",
    "types:write",
    "orders:read",
    "users:read",
    "tokens:write",
];

/// The scopes of a day-to-day content agent: everything but `users:read` (personal data) and
/// `tokens:write` (ui8kit/contract `EXPLICIT_SCOPES_V1`).
#[cfg(not(feature = "commerce"))]
pub const AGENT_SCOPES: &[&str] = &[
    "entries:read",
    "entries:write",
    "terms:read",
    "terms:write",
    "comments:read",
    "comments:write",
    "menus:read",
    "menus:write",
    "settings:read",
    "settings:write",
    "media:write",
    "graph:read",
    "revisions:read",
    "types:read",
    "types:write",
];

/// The agent scopes with the commerce feature: `orders:read` too (ui8kit/contract `AGENT_SCOPES_V1`).
#[cfg(feature = "commerce")]
pub const AGENT_SCOPES: &[&str] = &[
    "entries:read",
    "entries:write",
    "terms:read",
    "terms:write",
    "comments:read",
    "comments:write",
    "menus:read",
    "menus:write",
    "settings:read",
    "settings:write",
    "media:write",
    "graph:read",
    "revisions:read",
    "types:read",
    "types:write",
    "orders:read",
];

const PREFIX: &str = "bty_";
const DEFAULT_DAYS: i64 = 90;
const MAX_DAYS: i64 = 365;
const TABLE: &str = "api_tokens";
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

/// A stored token as the API lists it: never the secret, never the hash.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Token {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub scopes: Vec<String>,
    pub expires_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub revoked_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub last_used_at: String,
    pub created_at: String,
}

impl Token {
    /// Whether the token grants `scope` (a `:write` scope grants the matching `:read`).
    #[must_use]
    pub fn can(&self, scope: &str) -> bool {
        if self.scopes.iter().any(|s| s == scope) {
            return true;
        }
        scope
            .strip_suffix(":read")
            .is_some_and(|res| self.scopes.iter().any(|s| *s == format!("{res}:write")))
    }
}

/// Whether `token` (the public when `None`) grants `scope`.
pub(crate) fn can(token: Option<&Token>, scope: &str) -> bool {
    token.is_some_and(|t| t.can(scope))
}

fn random(n: usize) -> laravel::Result<String> {
    let mut bytes = vec![0u8; n];
    getrandom::fill(&mut bytes).map_err(|e| laravel::Error::msg(format!("random: {e}")))?;
    Ok(bytes
        .iter()
        .map(|b| char::from(ALPHABET[usize::from(*b) % ALPHABET.len()]))
        .collect())
}

fn hash_of(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Checks and sorts scopes (none is an error).
pub fn normalize_scopes<S: AsRef<str>>(input: &[S]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for scope in input {
        let scope = scope.as_ref().trim();
        if scope.is_empty() {
            continue;
        }
        if !SCOPES.contains(&scope) {
            return Err(format!(
                "unknown scope \"{scope}\" (known: {})",
                SCOPES.join(", ")
            ));
        }
        if !out.iter().any(|s| s == scope) {
            out.push(scope.to_owned());
        }
    }
    if out.is_empty() {
        return Err("a token needs at least one scope".into());
    }
    out.sort();
    Ok(out)
}

fn stamp_in_days(days: i64) -> String {
    let at = laravel::now().plus(days.days());
    at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn minute_ago() -> String {
    let at = laravel::now().minus(1.minutes());
    at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Creates a token and answers its secret (shown once; only its SHA-256 is stored).
pub async fn issue(
    name: &str,
    scopes: &[String],
    days: i64,
) -> laravel::Result<Result<(String, Token), String>> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return Ok(Err("a token needs a name of 1 to 100 characters".into()));
    }
    let scopes = match normalize_scopes(scopes) {
        Ok(s) => s,
        Err(e) => return Ok(Err(e)),
    };
    let days = if days <= 0 { DEFAULT_DAYS } else { days };
    if days > MAX_DAYS {
        return Ok(Err(format!("a token expires in at most {MAX_DAYS} days")));
    }
    let prefix = format!("{PREFIX}{}", random(10)?);
    let secret = format!("{prefix}_{}", random(40)?);
    let token = Token {
        id: new_id(),
        name: name.to_owned(),
        prefix,
        scopes,
        expires_at: stamp_in_days(days),
        created_at: now(),
        ..Token::default()
    };
    let scopes_json = Value::from(token.scopes.clone()).to_string();
    db::table(TABLE)
        .insert(values! {
            id: token.id.clone(),
            name: token.name.clone(),
            prefix: token.prefix.clone(),
            token_hash: hash_of(&secret),
            scopes: scopes_json,
            expires_at: token.expires_at.clone(),
            created_at: token.created_at.clone(),
        })
        .await?;
    Ok(Ok((secret, token)))
}

fn token_of(row: &Row) -> Token {
    let rec = &row.0;
    let scopes = serde_json::from_str::<Vec<String>>(&text(rec, "scopes")).unwrap_or_default();
    Token {
        id: text(rec, "id"),
        name: text(rec, "name"),
        prefix: text(rec, "prefix"),
        scopes,
        expires_at: text(rec, "expires_at"),
        revoked_at: text(rec, "revoked_at"),
        last_used_at: text(rec, "last_used_at"),
        created_at: text(rec, "created_at"),
    }
}

/// Every token, newest first (revoked and expired ones too).
pub async fn list() -> laravel::Result<Vec<Token>> {
    let rows: Vec<Row> = db::table(TABLE)
        .order_by(col("created_at").desc())
        .order_by(col("id").desc())
        .get()
        .await?;
    Ok(rows.iter().map(token_of).collect())
}

/// Revokes a token at once (false when there is no such active token).
pub async fn revoke(id: &str) -> laravel::Result<bool> {
    let n = db::table(TABLE)
        .filter(col("id").eq(id.to_owned()) & col("revoked_at").is_null())
        .update(values! { revoked_at: now() })
        .await?;
    Ok(n > 0)
}

/// The active token of a bearer secret, or `None` (malformed, unknown, revoked or expired).
pub async fn authenticate(secret: &str) -> laravel::Result<Option<Token>> {
    let secret = secret.trim();
    let Some(rest) = secret.strip_prefix(PREFIX) else {
        return Ok(None);
    };
    if rest.len() != 51 || rest.as_bytes().get(10) != Some(&b'_') || !rest.is_ascii() {
        return Ok(None);
    }
    let lookup = format!("{PREFIX}{}", &rest[..10]);
    let row: Option<Row> = db::table(TABLE)
        .filter(col("prefix").eq(lookup))
        .first()
        .await?;
    let Some(row) = row else { return Ok(None) };
    if !same(&text(&row.0, "token_hash"), &hash_of(secret)) {
        return Ok(None);
    }
    let mut token = token_of(&row);
    if !token.revoked_at.is_empty() || token.expires_at <= now() {
        return Ok(None);
    }
    // last_used_at at most once a minute: a busy agent does not write on every read.
    if token.last_used_at.is_empty() || token.last_used_at < minute_ago() {
        token.last_used_at = now();
        db::table(TABLE)
            .filter(col("id").eq(token.id.clone()))
            .update(values! { last_used_at: token.last_used_at.clone() })
            .await?;
    }
    Ok(Some(token))
}

/// `managed:token-create`: the host issues the first tokens with it (Studio's "Connect agent").
/// Prints `{token, record}` as JSON; the secret is not stored anywhere.
#[derive(clap::Parser)]
#[command(name = "managed:token-create")]
pub struct TokenCreate {
    /// The token name.
    #[arg(long, default_value = "agent")]
    name: String,
    /// Comma-separated scopes (default: every scope but users:read and tokens:write).
    #[arg(long)]
    scopes: Option<String>,
    /// Expiry in days.
    #[arg(long, default_value_t = DEFAULT_DAYS)]
    days: i64,
}

#[laravel::console::command]
impl TokenCreate {
    async fn handle(self, console: &mut Console) -> laravel::Result<u8> {
        let scopes: Vec<String> = match &self.scopes {
            Some(list) => list.split(',').map(str::to_owned).collect(),
            None => AGENT_SCOPES.iter().map(|s| (*s).to_owned()).collect(),
        };
        match issue(&self.name, &scopes, self.days).await? {
            Ok((secret, token)) => {
                console.line(json!({"token": secret, "record": token}).to_string());
                Ok(0)
            }
            Err(message) => {
                console.error(message);
                Ok(1)
            }
        }
    }
}

/// `managed:token-list`: every token as JSON (no secrets).
#[derive(clap::Parser)]
#[command(name = "managed:token-list")]
pub struct TokenList {}

#[laravel::console::command]
impl TokenList {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        let all = list().await?;
        console.line(json!({"data": all}).to_string());
        Ok(())
    }
}

/// `managed:token-revoke ID`: revokes a token at once.
#[derive(clap::Parser)]
#[command(name = "managed:token-revoke")]
pub struct TokenRevoke {
    /// The token id.
    id: String,
}

#[laravel::console::command]
impl TokenRevoke {
    async fn handle(self, console: &mut Console) -> laravel::Result<u8> {
        if revoke(&self.id).await? {
            console.line(json!({"revoked": true}).to_string());
            Ok(0)
        } else {
            console.error("No active token with that id.");
            Ok(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_scopes_grant_read() {
        let t = Token {
            scopes: vec!["entries:write".into(), "graph:read".into()],
            ..Token::default()
        };
        assert!(t.can("entries:read"));
        assert!(t.can("entries:write"));
        assert!(t.can("graph:read"));
        assert!(!t.can("terms:read"));
        assert!(!can(None, "entries:read"));
    }

    #[test]
    fn scopes_are_checked_and_sorted() {
        assert_eq!(
            normalize_scopes(&["terms:read", " entries:read", "terms:read", ""]),
            Ok(vec!["entries:read".to_owned(), "terms:read".to_owned()])
        );
        assert!(normalize_scopes(&["nope"]).is_err());
        assert!(normalize_scopes::<&str>(&[]).is_err());
        assert_eq!(AGENT_SCOPES.len(), SCOPES.len() - 2);
        assert!(AGENT_SCOPES.iter().all(|s| SCOPES.contains(s)));
    }

    #[test]
    fn hashes_are_sha256_hex() {
        assert_eq!(
            hash_of("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(same("ab", "ab"));
        assert!(!same("ab", "ac"));
        assert!(!same("ab", "abc"));
    }

    #[test]
    fn random_uses_the_lowercase_alphabet() {
        let s = random(40).unwrap();
        assert_eq!(s.len(), 40);
        assert!(s.bytes().all(|b| ALPHABET.contains(&b)));
    }
}
