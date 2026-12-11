//! Users and roles, read only (ui8kit/contract `user.schema.json`, `role.schema.json`): the panel
//! accounts of `admin_users` and the three built-in roles. Every route needs `users:read`, which a
//! token gets only when it is asked for by name: emails and sign-in identities are personal data.
//! A password, a password hash or a token secret is never part of an answer.

use admin::Row;
use laravel::db::{self, col};
use serde::Serialize;

use crate::adapter::{List, has_table, page_of, stamps, text};

const TABLE: &str = "admin_users";

/// A role (role.schema.json): the API scopes it stands for and what the panel lets it do.
/// Tokens are not bound to users in the starters; the scopes say which token a person of the
/// role should get.
#[derive(Clone, Debug, Serialize)]
pub struct Role {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub scopes: Vec<&'static str>,
    pub capabilities: Vec<&'static str>,
}

/// The built-in roles of the panel (`admin_users.role`; `crates/admin/src/auth.rs` policies).
#[must_use]
pub fn roles() -> Vec<Role> {
    vec![
        Role {
            id: "admin",
            label: "Administrator",
            description: "Everything, including deletes, content types and API tokens",
            scopes: crate::tokens::SCOPES.to_vec(),
            capabilities: vec![
                "panel.enter",
                "records.create",
                "records.update",
                "records.delete",
                "content_types.manage",
                "media.upload",
            ],
        },
        Role {
            id: "editor",
            label: "Editor",
            description: "Writes content and uploads media; no deletes, content types or tokens",
            scopes: vec![
                "entries:write",
                "terms:write",
                "comments:write",
                "menus:write",
                "settings:write",
                "media:write",
                "graph:read",
                "revisions:read",
                "types:read",
            ],
            capabilities: vec![
                "panel.enter",
                "records.create",
                "records.update",
                "media.upload",
            ],
        },
        Role {
            id: "viewer",
            label: "Viewer",
            description: "Reads content; cannot enter the panel",
            scopes: vec![
                "entries:read",
                "terms:read",
                "comments:read",
                "menus:read",
                "settings:read",
                "graph:read",
                "revisions:read",
                "types:read",
            ],
            capabilities: Vec::new(),
        },
    ]
}

/// A sign-in identity: the local login, or the OIDC subject (the only claim stored).
#[derive(Clone, Debug, Serialize)]
pub struct Identity {
    pub provider: &'static str,
    pub sub: String,
}

/// A user (user.schema.json).
#[derive(Clone, Debug, Serialize)]
pub struct User {
    pub id: String,
    pub display_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub email: String,
    pub roles: Vec<String>,
    pub status: &'static str,
    pub identities: Vec<Identity>,
    pub created_at: String,
    pub updated_at: String,
}

fn role_id(role: &str) -> bool {
    let b = role.as_bytes();
    !b.is_empty()
        && b.len() <= 63
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

fn user_of(r: &Row) -> User {
    let rec = &r.0;
    let (id, email, name) = (text(rec, "id"), text(rec, "email"), text(rec, "name"));
    let role = text(rec, "role");
    let external = text(rec, "external_id");
    let identity = match text(rec, "provider").as_str() {
        "" | "local" if !email.trim().is_empty() => Some(Identity {
            provider: "password",
            sub: email.trim().to_owned(),
        }),
        "" | "local" => None,
        _ if !external.trim().is_empty() => Some(Identity {
            provider: "oidc",
            sub: external.trim().to_owned(),
        }),
        _ => None,
    };
    let display = [name.trim(), email.trim()]
        .into_iter()
        .find(|s| !s.is_empty())
        .map_or_else(|| format!("User {id}"), str::to_owned);
    let (created_at, updated_at) = stamps(rec);
    User {
        display_name: display,
        email: email.trim().to_owned(),
        roles: if role_id(&role) {
            vec![role]
        } else {
            Vec::new()
        },
        status: "active",
        identities: identity.into_iter().collect(),
        created_at,
        updated_at,
        id,
    }
}

async fn all_users() -> laravel::Result<Vec<User>> {
    if !has_table(TABLE).await {
        return Ok(Vec::new());
    }
    let rows: Vec<Row> = db::table(TABLE)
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
        .order_by(col("created_at"))
        .order_by(col("id"))
        .get()
        .await?;
    Ok(rows.iter().map(user_of).collect())
}

/// The users, oldest first; `role` keeps one role, `q` a part of the name or email.
pub(crate) async fn users_of(
    role: &str,
    q: &str,
    page: usize,
    per_page: usize,
) -> laravel::Result<List<User>> {
    let needle = q.trim().to_lowercase();
    let out: Vec<User> = all_users()
        .await?
        .into_iter()
        .filter(|u| role.is_empty() || u.roles.iter().any(|r| r == role))
        .filter(|u| {
            needle.is_empty()
                || format!("{} {}", u.display_name, u.email)
                    .to_lowercase()
                    .contains(&needle)
        })
        .collect();
    Ok(page_of(page, per_page, &out))
}

/// One user by id.
pub(crate) async fn user(id: &str) -> laravel::Result<Option<User>> {
    Ok(all_users().await?.into_iter().find(|u| u.id == id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_grant_known_scopes_only() {
        for r in roles() {
            assert!(role_id(r.id));
            assert!(
                r.scopes.iter().all(|s| crate::tokens::SCOPES.contains(s)),
                "{}",
                r.id
            );
        }
        assert!(roles()[0].scopes.contains(&"users:read"));
        assert!(!roles()[1].scopes.contains(&"users:read"));
    }

    #[test]
    fn a_user_never_carries_a_password_hash() {
        let mut rec = admin::values::Record::new();
        for (k, v) in [
            ("id", "u1"),
            ("email", "ann@example.com"),
            ("name", ""),
            ("role", "editor"),
            ("provider", "local"),
            ("password_hash", "$argon2id$secret"),
            ("created_at", "2026-12-11 10:00:00"),
        ] {
            rec.insert(k.into(), serde_json::Value::String(v.into()));
        }
        let u = user_of(&Row(rec));
        let body = serde_json::to_string(&u).unwrap();
        assert!(!body.contains("argon2") && !body.contains("password_hash"));
        assert_eq!(u.display_name, "ann@example.com");
        assert_eq!(u.identities[0].provider, "password");
        assert_eq!(u.roles, ["editor"]);
    }
}
