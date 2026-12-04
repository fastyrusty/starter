use laravel::Application;
use laravel::foundation::ApplicationBuilder;

use crate::config::StarterConfig;
use crate::presets::{self, Preset};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_providers(|providers| {
            providers.add(ui::UiServiceProvider);
            providers.add(admin::AdminPanel::new(presets::panel));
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
            let preset = Preset::from_config(config.section::<StarterConfig>());
            routing
                .web(move |route| {
                    presets::routes(route, preset);
                    crate::ui8kit::routes(route);
                })
                .health("/healthz");
        })
}

pub fn create() -> Application {
    configure().create()
}
