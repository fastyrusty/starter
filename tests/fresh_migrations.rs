//! End-to-end migration of a new, empty database followed by the entity:bind command.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::Path;
use std::process::{Command, Output};

use laravel::config::database::ConnectionConfig;
use laravel::db::{self, AssertSqlSafe};
use serde_json::Value;

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

fn cli(dir: &Path, driver: &str, url: &str, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_site"));
    command
        .current_dir(dir)
        .env_clear()
        .env("APP_ENV", "testing")
        .env("DB_CONNECTION", driver)
        .env("DATABASE_URL", url)
        .args(args);
    for key in ["PATH", "SystemRoot", "TEMP", "TMP", "TMPDIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    ok(command.output())
}

fn success(output: &Output) -> String {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn postgres_database_url(url: &str, name: &str) -> String {
    let (main, query) = match url.split_once('?') {
        Some((main, query)) => (main, Some(query)),
        None => (url, None),
    };
    let (scheme, rest) = main
        .split_once("://")
        .unwrap_or_else(|| panic!("TEST_DATABASE_URL must be a PostgreSQL URL"));
    let authority = rest.split('/').next().unwrap_or_default();
    let base = format!("{scheme}://{authority}/{name}");
    match query {
        Some(query) => format!("{base}?{query}"),
        None => base,
    }
}

async fn sql(conn: &db::Connection, statement: &str) -> laravel::Result<()> {
    conn.query(AssertSqlSafe(statement.to_owned()))
        .unprepared()
        .await
        .map(|_| ())
}

#[test]
fn fresh_database_migrates_end_to_end_and_binds_without_drift() {
    let runtime = ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build());
    let app = common::builder().create();
    runtime.block_on(app.scope(async || {
        let name = format!(
            "starter_fresh_{}",
            ulid::Ulid::new().to_string().to_lowercase()
        );
        let dir = std::env::temp_dir().join(&name);
        ok(std::fs::create_dir_all(&dir));

        let [(_, driver), (_, configured)] = common::database_env();
        let admin = if driver == "postgres" {
            let admin = ok(db::manager().connect(ConnectionConfig::new(configured.clone())));
            ok(sql(&admin, &format!("CREATE DATABASE \"{name}\"")).await);
            Some(admin)
        } else {
            None
        };
        let url = if admin.is_some() {
            postgres_database_url(&configured, &name)
        } else {
            let file = dir.join("fresh.sqlite");
            drop(ok(std::fs::File::create(&file)));
            format!("sqlite://{}", file.display())
        };

        let conn = ok(db::manager().connect(ConnectionConfig::new(url.clone())));
        let tables_sql = if driver == "postgres" {
            "SELECT table_name AS name FROM information_schema.tables WHERE table_schema = 'public'"
        } else {
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'"
        };
        let initial: Vec<entity::DynamicRow> = ok(conn
            .query(AssertSqlSafe(tables_sql.to_owned()))
            .select_as()
            .await);

        // Close the connection before running the CLI so cleanup cannot wait on it.
        conn.close().await;

        let checked = catch_unwind(AssertUnwindSafe(|| {
            assert!(initial.is_empty(), "new database must not contain tables");
            success(&cli(&dir, &driver, &url, &["migrate", "--force"]));

            let report: Value = ok(serde_json::from_str(&success(&cli(
                &dir,
                &driver,
                &url,
                &["entity:bind"],
            ))));
            assert_eq!(report["ok"], true, "{report}");
            assert_eq!(report["engine"], driver, "{report}");
            assert_eq!(
                report["fingerprint"],
                entity::embedded_model().fingerprint,
                "{report}"
            );
            assert_eq!(report["stored_fingerprint"], report["fingerprint"]);
            assert_eq!(report["missing_tables"], serde_json::json!([]));
            assert_eq!(report["missing_columns"], serde_json::json!({}));
            assert_eq!(report["drift_reasons"], serde_json::json!([]));

            success(&cli(&dir, &driver, &url, &["migrate", "--force"]));
        }));

        let inspect = ok(db::manager().connect(ConnectionConfig::new(url.clone())));
        let recorded: laravel::Result<Vec<entity::DynamicRow>> = inspect
            .query(AssertSqlSafe(
                "SELECT migration FROM migrations ORDER BY migration".to_owned(),
            ))
            .select_as()
            .await;
        let tables: laravel::Result<Vec<entity::DynamicRow>> = inspect
            .query(AssertSqlSafe(tables_sql.to_owned()))
            .select_as()
            .await;
        inspect.close().await;

        if let Some(admin) = admin {
            ok(sql(
                &admin,
                &format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)"),
            )
            .await);
            admin.close().await;
        }
        let _ = std::fs::remove_dir_all(&dir);

        if let Err(panic) = checked {
            resume_unwind(panic);
        }

        let recorded: Vec<String> = ok(recorded)
            .iter()
            .filter_map(|r| r.0.get("migration").and_then(Value::as_str))
            .map(str::to_owned)
            .collect();
        let migrations = ok(std::fs::read_dir(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("database/migrations"),
        ));
        let mut expected: Vec<String> = migrations
            .map(|entry| ok(entry).path())
            .filter(|path| path.extension().is_some_and(|e| e == "rs"))
            .filter_map(|path| path.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect();
        expected.sort();
        assert_eq!(recorded, expected);

        let tables: Vec<String> = ok(tables)
            .iter()
            .filter_map(|r| r.0.get("name").and_then(Value::as_str))
            .map(str::to_owned)
            .collect();
        for table in [
            "migrations",
            "sessions",
            "users",
            "api_tokens",
            "_entity_meta",
        ] {
            assert!(tables.iter().any(|t| t == table), "{table} is missing");
        }
    }));
}
