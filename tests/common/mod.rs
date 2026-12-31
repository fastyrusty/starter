//! Shared database selection for integration tests.

/// Integration tests use in-memory SQLite unless TEST_DATABASE_URL names a PostgreSQL test database.
/// Laravel gives each test an isolated copy of that database.
pub fn database_env() -> [(&'static str, String); 2] {
    match std::env::var("TEST_DATABASE_URL") {
        Ok(url) if !url.is_empty() => {
            if cfg!(not(feature = "postgres")) {
                panic!("TEST_DATABASE_URL requires --features postgres");
            }
            assert!(
                url.starts_with("postgres://") || url.starts_with("postgresql://"),
                "TEST_DATABASE_URL must be a PostgreSQL URL"
            );
            [("DB_CONNECTION", "postgres".into()), ("DATABASE_URL", url)]
        }
        _ => [
            ("DB_CONNECTION", "sqlite".into()),
            ("DATABASE_URL", "sqlite::memory:".into()),
        ],
    }
}

pub fn builder() -> laravel::foundation::ApplicationBuilder {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("BCRYPT_ROUNDS", "4"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "database"),
            ("ADMIN_EMAIL", "admin@example.com"),
            ("ADMIN_PASSWORD", "password"),
        ])
        .with_envs(database_env())
}
