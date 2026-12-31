//! System table migrations shared with fastygo/laravel-starter.

use entity::DynamicRow;
use laravel::db::{self, AssertSqlSafe, Values, col};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const REMEMBER_MIGRATION: &str = "2027_01_01_000000_add_remember_token_to_users";

fn test_app() -> Application {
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
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
        ])
        .refresh_database()
        .create()
}

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    match result {
        Ok(value) => value,
        Err(e) => panic!("{e}"),
    }
}

async fn rows(table: &str) -> Vec<DynamicRow> {
    ok(db::table(table).get().await)
}

#[laravel::test(app = test_app)]
async fn users_have_nullable_remember_token(app: Application) {
    ok(app::seeders::seed_all().await);
    let conn = ok(db::default_connection());
    let columns = ok(conn.schema().columns("users").await);
    let Some(column) = columns.iter().find(|c| c.name == "remember_token") else {
        panic!("users.remember_token is missing");
    };
    assert!(column.type_name.eq_ignore_ascii_case("text"));
    assert!(column.nullable);

    let users = rows("users").await;
    assert!(!users.is_empty());
    for user in &users {
        assert_eq!(user.0.get("remember_token"), Some(&Value::Null));
    }

    let migrations = rows("migrations").await;
    assert!(
        migrations
            .iter()
            .any(|m| m.0.get("migration").and_then(Value::as_str) == Some(REMEMBER_MIGRATION))
    );

    // A stored remember token can be cleared back to NULL and is never exposed by the API.
    let secret = "test-only-remember-token-hash";
    ok(db::table("users")
        .filter(col("email").eq("admin@example.com"))
        .update(Values::new().set("remember_token", secret))
        .await);

    let user = match ok(app::auth::User::find_by_email("admin@example.com").await) {
        Some((user, _)) => user,
        None => panic!("admin user is missing"),
    };
    let serialized = ok(serde_json::to_string(&user));
    assert!(!serialized.contains("password_hash"));
    assert!(!serialized.contains("remember_token"));
    assert!(!serialized.contains(secret));

    let (_, token) =
        ok(app::tokens::create_token("users-reader", &["users:read".into()], None).await);
    let auth = format!("Bearer {token}");
    for path in [
        "/api/v1/users".to_owned(),
        format!("/api/v1/users/{}", user.id),
    ] {
        let response = app.get(path).header("authorization", &auth).await;
        response.assert_ok();
        let body = response.text();
        assert!(body.contains("admin@example.com"));
        assert!(!body.contains("password_hash"));
        assert!(!body.contains("remember_token"));
        assert!(!body.contains(secret));
    }

    let mcp = app
        .post("/mcp")
        .json(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "list_users", "arguments": {} }
        }))
        .header("authorization", &auth)
        .await;
    mcp.assert_ok();
    let body = mcp.text();
    assert!(body.contains("admin@example.com"));
    assert!(!body.contains("password_hash"));
    assert!(!body.contains("remember_token"));
    assert!(!body.contains(secret));

    ok(db::table("users")
        .filter(col("email").eq("admin@example.com"))
        .update(Values::new().set("remember_token", Option::<String>::None))
        .await);
    assert_eq!(
        rows("users").await[0].0.get("remember_token"),
        Some(&Value::Null)
    );
}

#[laravel::test(app = test_app)]
async fn existing_database_upgrades_in_place(_app: Application) {
    ok(app::seeders::seed_all().await);
    let conn = ok(db::default_connection());

    // Restore the schema of a database created before the remember_token migration.
    if ok(conn.schema().has_column("users", "remember_token").await) {
        ok(conn
            .query(AssertSqlSafe(
                "ALTER TABLE users DROP COLUMN remember_token".to_owned(),
            ))
            .statement()
            .await);
    }
    ok(conn
        .query(AssertSqlSafe(
            "DELETE FROM migrations WHERE migration = '2027_01_01_000000_add_remember_token_to_users'"
                .to_owned(),
        ))
        .statement()
        .await);
    let before = rows("users").await;
    let previous_migrations = rows("migrations").await;

    assert_eq!(ok(db::migrate().await), 1);

    let mut after = rows("users").await;
    for user in &mut after {
        assert_eq!(user.0.remove("remember_token"), Some(Value::Null));
    }
    assert_eq!(
        before.iter().map(|r| &r.0).collect::<Vec<_>>(),
        after.iter().map(|r| &r.0).collect::<Vec<_>>()
    );
    let migrations = rows("migrations").await;
    assert_eq!(migrations.len(), previous_migrations.len() + 1);
    assert_eq!(ok(db::migrate().await), 0);
}
