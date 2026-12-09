//! Who is signed in to the panel, and what they may do.
//!
//! The panel depends only on [`AdminUser`] in the session (`admin.id`), never on how the person
//! signed in. The starter ships the `local` driver (email + bcrypt password in `admin_users`).
//! An OIDC driver (Authfly) replaces the login screen and fills `external_id` with the token's
//! `sub`; nothing else changes. See `docs/auth.md`.

use laravel::auth::{Authorizable, policy};
use laravel::config::Section;
use laravel::db::{self, col};
use laravel::http::{Middleware, Next, Request, Response};
use laravel::prelude::*;
use serde::Serialize;

use crate::resource::Resource;
use crate::store::Row;

/// Session key holding the signed-in admin's id.
pub const SESSION_KEY: &str = "admin.id";

/// Admin settings (`ADMIN_AUTH`, OIDC issuer and client id, `ADMIN_ENABLED`).
#[derive(Debug, Clone, Section)]
pub struct AdminConfig {
    /// `local` (built-in users) or `oidc` (an external identity provider such as Authfly).
    #[env("ADMIN_AUTH", default = "local")]
    pub driver: String,
    /// OIDC issuer URL (Authfly), for `ADMIN_AUTH=oidc`.
    #[env("ADMIN_OIDC_ISSUER")]
    pub oidc_issuer: Option<String>,
    /// OIDC client id, for `ADMIN_AUTH=oidc`.
    #[env("ADMIN_OIDC_CLIENT_ID")]
    pub oidc_client_id: Option<String>,
    /// `false` turns the panel off at run time (`/admin` is a 404); the API stays. A `headless`
    /// build has no panel at all.
    #[env("ADMIN_ENABLED", default = true)]
    pub enabled: bool,
}

/// A person who may use the panel, whatever driver signed them in.
#[derive(Debug, Clone, Serialize)]
pub struct AdminUser {
    /// ULID of the `admin_users` row.
    pub id: String,
    /// Lower-case email, unique.
    pub email: String,
    /// Display name.
    pub name: String,
    /// `admin` (everything) or `editor` (content, no deletes, no schema or users).
    pub role: String,
    /// `local` or the identity provider's name.
    pub provider: String,
    /// The provider's subject (`sub`) for external identities.
    pub external_id: Option<String>,
}

impl Authorizable for AdminUser {}

impl AdminUser {
    fn from_row(row: &Row) -> Option<Self> {
        let get = |key: &str| row.0.get(key).and_then(|v| v.as_str()).map(str::to_owned);
        Some(Self {
            id: get("id")?,
            email: get("email").unwrap_or_default(),
            name: get("name").unwrap_or_default(),
            role: get("role").unwrap_or_else(|| "editor".into()),
            provider: get("provider").unwrap_or_else(|| "local".into()),
            external_id: get("external_id"),
        })
    }

    /// The admin with this id, if any.
    pub async fn find(id: &str) -> laravel::Result<Option<Self>> {
        let row: Option<Row> = db::table("admin_users")
            .select(["id", "email", "name", "role", "provider", "external_id"])
            .filter(col("id").eq(id.to_owned()))
            .first()
            .await?;
        Ok(row.as_ref().and_then(Self::from_row))
    }

    /// The admin with this email (lower-cased) and their password hash, if any.
    pub async fn find_by_email(email: &str) -> laravel::Result<Option<(Self, Option<String>)>> {
        let row: Option<Row> = db::table("admin_users")
            .filter(col("email").eq(email.to_lowercase()))
            .first()
            .await?;
        Ok(row.and_then(|row| {
            let hash = row
                .0
                .get("password_hash")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            Self::from_row(&row).map(|user| (user, hash))
        }))
    }

    /// Whether the role is `admin` (everything, including deletes).
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }
}

/// The signed-in admin of this request, if any.
pub async fn current(session: &Session) -> laravel::Result<Option<AdminUser>> {
    match session.get::<String>(SESSION_KEY) {
        Some(id) => AdminUser::find(&id).await,
        None => Ok(None),
    }
}

/// The signed-in admin, or a 403 (the middleware already redirects guests).
pub async fn require(session: &Session) -> laravel::Result<AdminUser> {
    current(session)
        .await?
        .ok_or_else(|| laravel::abort_with(403, "Sign in to the admin panel."))
}

/// The documented development password (`ADMIN_PASSWORD` default). Never accepted in production.
pub const DEFAULT_PASSWORD: &str = "password";

/// Minimum length of an admin password in production.
pub const MIN_PRODUCTION_PASSWORD: usize = 12;

/// Whether a password may be used for an admin in production: not the default, long enough.
#[must_use]
pub fn strong_enough(password: &str) -> bool {
    password != DEFAULT_PASSWORD
        && !password.starts_with("change-me")
        && password.chars().count() >= MIN_PRODUCTION_PASSWORD
}

/// Whether a login with this password is refused outright: the default password never signs
/// in when `APP_ENV=production`, even if an account still has it (say, a copied dev database).
#[must_use]
pub fn default_password_refused(production: bool, password: &str) -> bool {
    production && password == DEFAULT_PASSWORD
}

/// Create or update a local admin. Used by `admin:user` and seeders.
pub async fn upsert_local_user(
    email: &str,
    name: &str,
    password: &str,
    role: &str,
) -> laravel::Result<String> {
    let hash = laravel::hash::make(password).await?;
    let hash: String = hash.as_str().to_owned();
    let email = email.to_lowercase();
    let now = crate::util::now();
    if let Some((user, _)) = AdminUser::find_by_email(&email).await? {
        db::table("admin_users")
            .filter(col("id").eq(user.id.clone()))
            .update(
                db::Values::new()
                    .set("name", name.to_owned())
                    .set("password_hash", hash)
                    .set("role", role.to_owned())
                    .set("updated_at", now),
            )
            .await?;
        return Ok(user.id);
    }
    let id = crate::util::new_id();
    db::table("admin_users")
        .insert(
            db::Values::new()
                .set("id", id.clone())
                .set("email", email)
                .set("name", name.to_owned())
                .set("password_hash", hash)
                .set("role", role.to_owned())
                .set("provider", "local".to_owned())
                .set("created_at", now.clone())
                .set("updated_at", now),
        )
        .await?;
    Ok(id)
}

/// Abilities on a resource.
pub struct ResourcePolicy;

#[policy]
impl ResourcePolicy {
    /// List and view records: admins and editors.
    pub fn view_any(user: &AdminUser, _resource: &Resource) -> bool {
        matches!(user.role.as_str(), "admin" | "editor")
    }

    /// Create records: admins and editors, never on read-only resources.
    pub fn create(user: &AdminUser, resource: &Resource) -> bool {
        !resource.read_only && matches!(user.role.as_str(), "admin" | "editor")
    }

    /// Update records: admins and editors, never on read-only resources.
    pub fn update(user: &AdminUser, resource: &Resource) -> bool {
        !resource.read_only && matches!(user.role.as_str(), "admin" | "editor")
    }

    /// Delete records: admins only, never on read-only resources.
    pub fn delete(user: &AdminUser, resource: &Resource) -> bool {
        !resource.read_only && user.is_admin()
    }
}

/// Abilities on the panel itself.
pub struct PanelPolicy;

#[policy]
impl PanelPolicy {
    /// Enter the panel at all: admins and editors.
    pub fn enter(user: &AdminUser) -> bool {
        matches!(user.role.as_str(), "admin" | "editor")
    }

    /// Create, change or delete runtime content types: admins only.
    pub fn manage_content_types(user: &AdminUser) -> bool {
        user.is_admin()
    }

    /// Upload to the media library: admins and editors.
    pub fn upload_media(user: &AdminUser) -> bool {
        matches!(user.role.as_str(), "admin" | "editor")
    }
}

/// Sends guests to the login page and shares `admin_user` with every view.
/// Apps use it for their own signed-in screens too (`/app/...` in dashboard presets).
#[derive(Clone)]
pub struct RequireAdmin {
    /// Where guests are sent (`/admin/login`); `?next=` carries the page they wanted.
    pub login_path: String,
}

impl Default for RequireAdmin {
    fn default() -> Self {
        Self {
            login_path: "/admin/login".into(),
        }
    }
}

impl Middleware for RequireAdmin {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let user = current(request.session()?).await?;
        let Some(user) = user else {
            if request.wants_json() {
                return Err(laravel::abort_with(401, "Unauthenticated."));
            }
            let next_url = request
                .uri()
                .path_and_query()
                .map(|p| p.as_str().to_owned())
                .unwrap_or_default();
            let target = format!("{}?next={}", self.login_path, urlencode(&next_url));
            return Ok(Redirect::to(target).into_response());
        };
        user.authorize(PanelPolicy::enter, ()).await?;
        laravel::view::share("admin_user", &user);
        Ok(next.run(request).await)
    }
}

/// Percent-encode a path or query value (keeps `/`), for `?next=` links.
pub fn urlencode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Only same-site relative paths may be used as a post-login target.
pub fn safe_next(next: Option<&str>, fallback: &str) -> String {
    match next {
        Some(path) if path.starts_with('/') && !path.starts_with("//") && !path.contains('\\') => {
            path.to_owned()
        }
        _ => fallback.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_password_never_works_in_production() {
        assert!(default_password_refused(true, "password"));
        assert!(!default_password_refused(false, "password"));
        assert!(!default_password_refused(true, "a-long-passphrase"));
        assert!(!strong_enough("password"));
        assert!(!strong_enough("short-pass"));
        assert!(!strong_enough("change-me-to-a-long-random-password"));
        assert!(strong_enough("a-long-passphrase"));
    }

    fn user(role: &str) -> AdminUser {
        AdminUser {
            id: "u".into(),
            email: "u@example.com".into(),
            name: "U".into(),
            role: role.into(),
            provider: "local".into(),
            external_id: None,
        }
    }

    /// Read-only resources (order items, …) can be listed but never written, by any role.
    /// The role × action matrix over HTTP is `tests/permissions.rs`.
    #[test]
    fn read_only_resources_are_never_written() {
        let resource = Resource::table("order_items").read_only();
        for role in ["admin", "editor", "viewer"] {
            let u = user(role);
            assert_eq!(ResourcePolicy::view_any(&u, &resource), role != "viewer");
            assert!(!ResourcePolicy::create(&u, &resource), "{role} create");
            assert!(!ResourcePolicy::update(&u, &resource), "{role} update");
            assert!(!ResourcePolicy::delete(&u, &resource), "{role} delete");
        }
    }

    #[test]
    fn next_must_be_a_local_path() {
        assert_eq!(
            safe_next(Some("/admin/r/posts"), "/admin"),
            "/admin/r/posts"
        );
        assert_eq!(safe_next(Some("//evil.example"), "/admin"), "/admin");
        assert_eq!(safe_next(Some("https://evil.example"), "/admin"), "/admin");
    }
}
