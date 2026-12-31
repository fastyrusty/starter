//! System table migrations shared with fastygo/laravel-starter.

mod common;

use entity::DynamicRow;
use laravel::db::{self, AssertSqlSafe, Values, col};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const REMEMBER_MIGRATION: &str = "2027_01_01_000000_add_remember_token_to_users";

fn test_app() -> Application {
    common::builder().refresh_database().create()
}

fn ok<T, E: std::fmt::Display>(result: Result<T, E>) -> T {
    match result {
        Ok(value) => value,
        Err(e) => panic!("{e}"),
    }
}

async fn rows(table: &str) -> Vec<DynamicRow> {
    let conn = ok(db::default_connection());
    if ok(entity::active_engine()) != entity::Engine::Postgres {
        return ok(db::table(table).get().await);
    }

    // The driver evicts statements invalidated by DDL, but only retries outside a transaction.
    // A savepoint lets the test transaction recover and prepare the query again.
    let mut savepoint = ok(conn.begin().await);
    let result = ok(savepoint
        .scope(async |_| Ok(db::table(table).get().await))
        .await);
    match result {
        Ok(rows) => {
            ok(savepoint.commit().await);
            rows
        }
        Err(error) => {
            ok(savepoint.rollback().await);
            if error
                .to_string()
                .starts_with("cached plan must not change result type")
            {
                ok(db::table(table).get().await)
            } else {
                panic!("{error}");
            }
        }
    }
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

const AUTH_MIGRATION: &str = "2027_01_01_000001_add_auth_columns";
const AUTH_COLUMNS: [(&str, &str); 4] = [
    ("users", "email_verified_at"),
    ("users", "two_factor"),
    ("api_tokens", "tenant_id"),
    ("api_tokens", "revoked_at"),
];

async fn execute(sql: &str) {
    let conn = ok(db::default_connection());
    ok(conn.query(AssertSqlSafe(sql.to_owned())).statement().await);
}

async fn assert_auth_schema() {
    let conn = ok(db::default_connection());
    for (table, name) in AUTH_COLUMNS {
        let columns = ok(conn.schema().columns(table).await);
        let Some(column) = columns.iter().find(|c| c.name == name) else {
            panic!("{table}.{name} is missing");
        };
        assert!(
            column.type_name.eq_ignore_ascii_case("text"),
            "{table}.{name} should be TEXT, got {}",
            column.type_name
        );
        assert!(column.nullable, "{table}.{name} should be nullable");
        assert_eq!(
            column.default, None,
            "{table}.{name} should have no default"
        );
    }
    let indexes = ok(conn.schema().indexes("api_tokens").await);
    let Some(index) = indexes
        .iter()
        .find(|i| i.name == "api_tokens_tenant_id_index")
    else {
        panic!("api_tokens_tenant_id_index is missing");
    };
    assert_eq!(index.columns, vec!["tenant_id".to_owned()]);
    assert!(!index.unique);
}

async fn migration_names() -> Vec<String> {
    rows("migrations")
        .await
        .iter()
        .filter_map(|m| m.0.get("migration").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

#[laravel::test(app = test_app)]
async fn auth_columns_are_nullable_text_with_tenant_index(_app: Application) {
    ok(app::seeders::seed_all().await);
    ok(app::tokens::create_token("auth-columns", &[], None).await);
    assert_auth_schema().await;
    assert!(migration_names().await.iter().any(|m| m == AUTH_MIGRATION));

    for (table, name) in AUTH_COLUMNS {
        let initial = rows(table).await;
        assert!(!initial.is_empty());
        for row in &initial {
            assert_eq!(row.0.get(name), Some(&Value::Null), "{table}.{name}");
        }
        ok(db::table(table)
            .filter(
                col("id").eq(initial[0]
                    .0
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()),
            )
            .update(Values::new().set(name, "test-value"))
            .await);
        assert!(
            rows(table)
                .await
                .iter()
                .any(|r| r.0.get(name).and_then(Value::as_str) == Some("test-value"))
        );
        let id = initial[0]
            .0
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        ok(db::table(table)
            .filter(col("id").eq(id))
            .update(Values::new().set(name, Option::<String>::None))
            .await);
        for row in rows(table).await {
            assert_eq!(row.0.get(name), Some(&Value::Null), "{table}.{name}");
        }
    }
}

#[laravel::test(app = test_app)]
async fn auth_columns_upgrade_preserves_existing_rows(_app: Application) {
    ok(app::seeders::seed_all().await);
    ok(app::tokens::create_token("before-upgrade", &["users:read".into()], None).await);
    let conn = ok(db::default_connection());

    // Restore the schema of a database created before the auth columns migration.
    execute("DROP INDEX IF EXISTS api_tokens_tenant_id_index").await;
    for (table, name) in AUTH_COLUMNS {
        if ok(conn.schema().has_column(table, name).await) {
            execute(&format!("ALTER TABLE {table} DROP COLUMN {name}")).await;
        }
    }
    execute(&format!(
        "DELETE FROM migrations WHERE migration = '{AUTH_MIGRATION}'"
    ))
    .await;

    let users_before = rows("users").await;
    let tokens_before = rows("api_tokens").await;
    assert!(!users_before.is_empty());
    assert!(!tokens_before.is_empty());
    let mut expected_migrations = migration_names().await;
    expected_migrations.push(AUTH_MIGRATION.to_owned());
    expected_migrations.sort();

    assert_eq!(ok(db::migrate().await), 1);
    assert_auth_schema().await;

    for (table, before) in [("users", users_before), ("api_tokens", tokens_before)] {
        let mut after = rows(table).await;
        for row in &mut after {
            for (t, name) in AUTH_COLUMNS {
                if t == table {
                    assert_eq!(row.0.remove(name), Some(Value::Null), "{table}.{name}");
                }
            }
        }
        assert_eq!(
            before.iter().map(|r| &r.0).collect::<Vec<_>>(),
            after.iter().map(|r| &r.0).collect::<Vec<_>>()
        );
    }

    let mut migrations = migration_names().await;
    migrations.sort();
    assert_eq!(migrations, expected_migrations);
    assert_eq!(ok(db::migrate().await), 0);
}

#[laravel::test(app = test_app)]
async fn sensitive_auth_columns_are_never_exposed(app: Application) {
    ok(app::seeders::seed_all().await);
    let two_factor = "test-only-two-factor-secret";
    let remember_token = "test-only-remember-token-secret";
    ok(db::table("users")
        .filter(col("email").eq("admin@example.com"))
        .update(
            Values::new()
                .set("email_verified_at", "2027-01-01T00:00:00Z")
                .set("two_factor", two_factor)
                .set("remember_token", remember_token),
        )
        .await);

    let user = match ok(app::auth::User::find_by_email("admin@example.com").await) {
        Some((user, _)) => user,
        None => panic!("admin user is missing"),
    };
    let assert_hidden = |body: &str| {
        assert!(body.contains("admin@example.com"));
        for hidden in [
            "password_hash",
            "two_factor",
            "remember_token",
            two_factor,
            remember_token,
        ] {
            assert!(!body.contains(hidden), "response exposes {hidden}");
        }
    };
    assert_hidden(&ok(serde_json::to_string(&user)));
    let found = ok(app::auth::User::find(&user.id).await);
    assert_hidden(&ok(serde_json::to_string(&found)));

    let (_, token) =
        ok(app::tokens::create_token("users-reader", &["users:read".into()], None).await);
    let auth = format!("Bearer {token}");
    for path in [
        "/api/v1/users".to_owned(),
        format!("/api/v1/users/{}", user.id),
    ] {
        let response = app.get(path).header("authorization", &auth).await;
        response.assert_ok();
        assert_hidden(&response.text());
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
    assert_hidden(&mcp.text());
}
