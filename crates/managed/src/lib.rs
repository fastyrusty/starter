//! BuildY managed-mode add-on: the read-only contract REST API (Codex v0.4.0,
//! <https://schema.buildy.tw/>) under `/api/v1` and the API tokens that unlock drafts.
//!
//! The starter stays SQLite-first. The add-on registers its routes, its migration and its
//! console commands only when the host switched the project to its own PostgreSQL database and
//! turned it on (`BUILDY_MANAGED=1` with a `postgres://` `DATABASE_URL`). Otherwise nothing is
//! registered and `/api/v1/...` is a plain 404. The Go twin is `internal/managed` in
//! fastygo/laravel-starter; both serve the same JSON.

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

mod adapter;
#[cfg(feature = "commerce")]
mod commerce;
mod contract;
mod graph;
mod http;
mod mcp;
mod media;
mod reads;
mod records;
mod revisions;
mod tokens;
mod users;
mod writes;

pub use adapter::{Comment, Entry, Menu, MenuItem, Settings, Term};
/// The BuildY MCP contract crate (contract, presets, transport).
pub use buildy_mcp;
pub use graph::{Graph, GraphEdge, GraphNode};
pub use mcp::{MCP_PATH, Tool, tools};
pub use media::{MAX_IMAGE_BYTES, Media, encode_base64};
pub use revisions::Revision;
pub use tokens::{AGENT_SCOPES, SCOPES, Token, issue, list, normalize_scopes, revoke};

laravel::db::migrations!(fn migrations = "database/migrations");
#[cfg(feature = "commerce")]
laravel::db::migrations!(fn commerce_migrations = "database/commerce");

/// Path of the contract API.
pub const PREFIX: &str = "/api/v1";
/// Turns the add-on on (`1`); the host sets it with the project's database URL.
pub const ENV_MANAGED: &str = "BUILDY_MANAGED";
/// The contract locale of every record (BCP 47, default [`DEFAULT_LOCALE`]).
pub const ENV_LOCALE: &str = "BUILDY_LOCALE";
/// The locale when [`ENV_LOCALE`] is empty or not a BCP 47 tag.
pub const DEFAULT_LOCALE: &str = "en";
/// Turns on version checks on writes (`1`; 409 on a stale version, reserved for the Extended
/// license). Off: last write wins and every save keeps a revision.
pub const ENV_STRICT: &str = "BUILDY_STRICT_VERSIONS";
/// The contract version the records follow.
pub const CODEX_VERSION: &str = "0.4.0";

/// Whether the add-on serves: `BUILDY_MANAGED=1` and a PostgreSQL `DATABASE_URL`. A SQLite
/// project never mounts the API, whatever its environment says.
#[must_use]
pub fn enabled(managed: Option<&str>, database_url: Option<&str>) -> bool {
    let url = database_url.unwrap_or("").trim();
    managed.map(str::trim) == Some("1")
        && (url.starts_with("postgres://") || url.starts_with("postgresql://"))
}

/// The contract locale: `value` when it is a BCP 47 tag (`en`, `pt-BR`), else [`DEFAULT_LOCALE`].
#[must_use]
pub fn locale(value: Option<&str>) -> String {
    let value = value.unwrap_or("").trim();
    let mut parts = value.split('-');
    let first_ok = parts
        .next()
        .is_some_and(|p| (2..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase()));
    let rest_ok =
        parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()));
    if first_ok && rest_ok {
        value.to_owned()
    } else {
        DEFAULT_LOCALE.to_owned()
    }
}

/// What the adapter needs to know about the running site.
#[derive(Clone, Debug)]
pub struct Site {
    /// `SITE_NAME` or the preset's default name (settings title, manifest name).
    pub name: String,
    /// The starter version (manifest version).
    pub version: String,
    /// The entry kinds of the running preset: any of `page`, `post`, `service`, `case`.
    /// Runtime content types are added on top.
    pub kinds: Vec<&'static str>,
}

/// The add-on's switch, read once from the environment.
#[derive(Clone, Debug)]
struct Switch {
    on: bool,
    locale: String,
    strict: bool,
}

/// The state the routes read: the site and its locale.
#[derive(Clone, Debug)]
pub struct ManagedState {
    pub(crate) site: Arc<Site>,
    pub(crate) locale: String,
    pub(crate) strict: bool,
}

/// The managed-mode service provider. `site` describes the running site from the final config.
pub struct ManagedServiceProvider {
    site: fn(&Config) -> Site,
    always: bool,
}

impl ManagedServiceProvider {
    /// A provider whose site is described by `site`.
    #[must_use]
    pub fn new(site: fn(&Config) -> Site) -> Self {
        Self {
            site,
            always: false,
        }
    }

    /// A provider that mounts the add-on whatever the database. Tests only: the suite runs on
    /// in-memory SQLite, where [`ManagedServiceProvider::new`] never mounts anything.
    #[must_use]
    pub fn for_tests(site: fn(&Config) -> Site) -> Self {
        Self { site, always: true }
    }
}

impl ServiceProvider for ManagedServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let managed = env.get::<String>(ENV_MANAGED);
        let url = env.get::<String>("DATABASE_URL");
        let lang = env.get::<String>(ENV_LOCALE);
        let strict = env.get::<String>(ENV_STRICT);
        config.set(Switch {
            on: enabled(managed.as_deref(), url.as_deref()),
            locale: locale(lang.as_deref()),
            strict: strict.as_deref().map(str::trim) == Some("1"),
        });
    }

    fn register(&self, app: &mut Registrar) {
        let switch = app.config().section::<Switch>().clone();
        if !switch.on && !self.always {
            return;
        }
        let site = (self.site)(app.config());
        app.instance(ManagedState {
            site: Arc::new(site),
            locale: switch.locale,
            strict: switch.strict,
        });
        app.migrations().add(migrations());
        #[cfg(feature = "commerce")]
        app.migrations().add(commerce_migrations());
        app.commands()
            .add::<tokens::TokenCreate>()
            .add::<tokens::TokenList>()
            .add::<tokens::TokenRevoke>();
        app.routing().routes(http::routes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_postgres_with_the_flag_enables_the_add_on() {
        assert!(!enabled(None, Some("postgres://u@h/p")));
        assert!(!enabled(Some("1"), None));
        assert!(!enabled(Some("1"), Some("sqlite:///tmp/x.sqlite")));
        assert!(!enabled(Some("true"), Some("postgres://u@h/p")));
        assert!(enabled(Some("1"), Some("postgres://u@h/p")));
        assert!(enabled(Some(" 1 "), Some("postgresql://u@h/p")));
    }

    #[test]
    fn locale_falls_back_to_en() {
        assert_eq!(locale(Some("ru")), "ru");
        assert_eq!(locale(Some("pt-BR")), "pt-BR");
        assert_eq!(locale(Some("EN")), "en");
        assert_eq!(locale(Some("")), "en");
        assert_eq!(locale(None), "en");
        assert_eq!(locale(Some("x")), "en");
    }
}
