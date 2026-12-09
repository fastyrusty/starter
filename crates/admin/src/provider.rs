//! [`AdminCore`]: the part of the admin crate every build registers, with or without the panel.

use laravel::config::Config;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

laravel::db::migrations!(fn migrations = "database/migrations");

/// The admin core as a service provider: the `admin_users`, `content_types`, `content_records`
/// and `media` tables (its migration), the public `GET /media/{file}` route, the `admin:user`
/// command and the [`crate::auth::AdminConfig`] section. The panel ([`crate::AdminPanel`]) and
/// the managed API need it; a `headless` build registers only this.
pub struct AdminCore;

impl ServiceProvider for AdminCore {
    fn config(&self, config: &mut Config, env: &laravel::config::Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.discover(env!("CARGO_CRATE_NAME"));
        app.routing().web(crate::support::routes);
    }
}
