//! End-to-end integration tests for fastyrusty/starter on Entity v3 (urn:smarty-cab:entity:3).

use laravel::db::{self, AssertSqlSafe};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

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

#[laravel::test(app = test_app)]
async fn bind_and_healthz_and_drift_detection(app: Application) {
    if let Err(e) = app::seeders::seed_all().await {
        panic!("seed_all failed: {e}");
    }

    let res = app.get("/healthz").await;
    res.assert_ok();
    let body: Value = res.json();
    assert_eq!(body["status"], "ok");
    assert_eq!(
        body["fingerprint"],
        "3:ce34d2f6db625210ab7b8acc4fdfc582e0b1d0e87eef3dd11f999340be3c8b7f"
    );
    assert_eq!(body["drift"], false);

    // Simulate schema drift in _entity_meta
    let Ok(conn) = db::default_connection() else {
        panic!("default connection");
    };
    let r = conn
        .query(AssertSqlSafe(
            "UPDATE \"_entity_meta\" SET fingerprint = '3:deadbeef' WHERE id = 1".to_owned(),
        ))
        .statement()
        .await;
    assert!(r.is_ok());

    let drifted = app.get("/healthz").await;
    drifted.assert_status(503);
    let d_body: Value = drifted.json();
    assert_eq!(d_body["drift"], true);
}

#[laravel::test(app = test_app)]
async fn rest_api_crud_versioning_and_pii_scopes(app: Application) {
    if let Err(e) = app::seeders::seed_all().await {
        panic!("seed_all failed: {e}");
    }

    let Ok((_, default_tok)) = app::tokens::create_token("agent", &[], None).await else {
        panic!("create default token");
    };
    let Ok((_, pii_tok)) = app::tokens::create_token(
        "admin-agent",
        &[
            "collections:read".into(),
            "collections:write".into(),
            "orders:read".into(),
            "users:read".into(),
            "tokens:write".into(),
        ],
        None,
    )
    .await
    else {
        panic!("create pii token");
    };

    // Unauthenticated API call -> 401
    app.get("/api/v1/collections/posts")
        .await
        .assert_status(401);

    let auth_default = format!("Bearer {default_tok}");
    let auth_pii = format!("Bearer {pii_tok}");

    let posts = app
        .get("/api/v1/collections/posts")
        .header("authorization", &auth_default)
        .await;
    posts.assert_ok();
    let posts_json: Value = posts.json();
    assert_eq!(posts_json["total"], 1);

    // Explicit-only PII scopes rejected for default agent token
    app.get("/api/v1/collections/orders")
        .header("authorization", &auth_default)
        .await
        .assert_status(403);

    app.get("/api/v1/users")
        .header("authorization", &auth_default)
        .await
        .assert_status(403);

    // Explicit PII token allowed, and password_hash never leaked
    app.get("/api/v1/collections/orders")
        .header("authorization", &auth_pii)
        .await
        .assert_ok();

    let users_ok = app
        .get("/api/v1/users")
        .header("authorization", &auth_pii)
        .await;
    users_ok.assert_ok();
    let users_body = users_ok.text();
    assert!(!users_body.contains("password_hash"));
    assert!(!users_body.contains("remember_token"));
    assert!(users_body.contains("admin@example.com"));

    // Create + Patch (with optimistic version check) + Delete on posts
    let created = app
        .post("/api/v1/collections/posts")
        .json(json!({
            "title": "Second Post",
            "slug": "second-post",
            "bodyMd": "Hello Entity v3",
            "status": "draft"
        }))
        .header("authorization", &auth_default)
        .await;
    created.assert_status(201);
    let rec: Value = created.json();
    let id = rec["id"].as_str().unwrap_or("");
    assert!(!id.is_empty());
    assert_eq!(rec["version"], 1);

    // Stale version -> 409 Conflict
    app.patch(format!("/api/v1/collections/posts/{id}"))
        .json(json!({ "title": "Stale" }))
        .header("authorization", &auth_default)
        .header("if-match", "99")
        .await
        .assert_status(409);

    // Matching version -> 200 and version increments to 2
    let patched = app
        .patch(format!("/api/v1/collections/posts/{id}"))
        .json(json!({ "title": "Updated Post", "status": "published" }))
        .header("authorization", &auth_default)
        .header("if-match", "1")
        .await;
    patched.assert_ok();
    let p_rec: Value = patched.json();
    assert_eq!(p_rec["version"], 2);
    assert_eq!(p_rec["title"], "Updated Post");

    app.delete(format!("/api/v1/collections/posts/{id}"))
        .header("authorization", &auth_default)
        .await
        .assert_ok();
}

#[laravel::test(app = test_app)]
async fn mcp_and_public_ssr_pages(app: Application) {
    if let Err(e) = app::seeders::seed_all().await {
        panic!("seed_all failed: {e}");
    }

    let Ok((_, tok)) = app::tokens::create_token("mcp-agent", &[], None).await else {
        panic!("create token");
    };

    for path in [
        "/",
        "/blog",
        "/blog/welcome-to-entity-v3",
        "/pages/about",
        "/shop",
        "/shop/entity-v3-starter-kit",
        "/contact",
    ] {
        let r = app.get(path).await;
        r.assert_ok();
    }

    let auth = format!("Bearer {tok}");
    let mcp_model = app
        .post("/mcp")
        .json(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "entity_model", "arguments": {} }
        }))
        .header("authorization", &auth)
        .await;
    mcp_model.assert_ok();
    let mj: Value = mcp_model.json();
    assert_eq!(
        mj["result"]["structuredContent"]["fingerprint"],
        "3:ce34d2f6db625210ab7b8acc4fdfc582e0b1d0e87eef3dd11f999340be3c8b7f"
    );

    let mcp_users = app
        .post("/mcp")
        .json(json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "list_users", "arguments": {} }
        }))
        .header("authorization", &auth)
        .await;
    mcp_users.assert_ok();
    let uj: Value = mcp_users.json();
    assert_eq!(uj["error"]["code"], -32001);
}
