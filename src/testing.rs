use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Create a fresh application for tests.
pub fn create() -> Application {
    configure().create()
}

/// The test application for the preset in `APP_PRESET` (default `corporate`).
pub fn configure() -> ApplicationBuilder {
    preset("corporate")
}

/// The test application running a given preset, on a fresh in-memory database.
pub fn preset(name: &str) -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("APP_PRESET", name),
            ("BCRYPT_ROUNDS", "4"),
            ("CACHE_STORE", "memory"),
            ("MAIL_MAILER", "log"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "memory"),
            ("ADMIN_EMAIL", "admin@example.com"),
            ("ADMIN_PASSWORD", "password"),
        ])
        .refresh_database()
}
