use laravel::Application;
use laravel::foundation::ApplicationBuilder;

use crate::config::StarterConfig;
use crate::presets::{self, Preset};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_providers(|providers| {
            providers.add(ui::UiServiceProvider);
            providers.add(admin::AdminPanel::new(presets::panel));
        })
        .with_views(|views, _| {
            views.namespace("site", laravel::embed!("resources/views"));
        })
        .with_routing(|routing, config| {
            let preset = Preset::from_config(config.section::<StarterConfig>());
            routing
                .web(move |route| presets::routes(route, preset))
                .health("/healthz");
        })
}

pub fn create() -> Application {
    configure().create()
}
