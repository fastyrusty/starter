//! Laravel Rust application wiring for the Entity v3 starter.

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

use crate::config::StarterConfig;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_providers(|providers| {
            providers.add(ui::UiServiceProvider);
        })
        .with_views(|views, _| {
            views.namespace("site", laravel::embed!("resources/views"));
        })
        .with_middleware(|middleware, config| {
            let starter = config.section::<StarterConfig>();
            let proxies: Vec<&str> = starter
                .trusted_proxies
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect();
            if !proxies.is_empty() {
                middleware.trust_proxies(proxies);
            }
        })
        .with_routing(|routing, config| {
            let admin_enabled = config.section::<StarterConfig>().admin_enabled;
            routing
                .api_prefix("")
                .api(crate::api::routes)
                .web(move |route| {
                    crate::web::routes(route);
                    #[cfg(not(feature = "headless"))]
                    if admin_enabled {
                        crate::admin::routes(route);
                    }
                    let _ = admin_enabled;
                });
        })
}

pub fn create() -> Application {
    configure().create()
}
