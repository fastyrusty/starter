//! The managed-mode add-on (`crates/managed`) is off unless the host turns it on with
//! `BUILDY_MANAGED=1` and a PostgreSQL `DATABASE_URL`: a SQLite site has no `/api/v1` routes,
//! even with the flag set. The API itself is checked on PostgreSQL by `scripts/managed-smoke.sh`.

use laravel::testing::prelude::*;

fn app() -> Application {
    app::testing::configure().create()
}

fn app_flagged_on_sqlite() -> Application {
    app::testing::configure()
        .with_env("BUILDY_MANAGED", "1")
        .create()
}

#[laravel::test(app = app)]
async fn an_unmanaged_site_has_no_contract_api(app: Application) {
    for path in ["/api/v1/entries", "/api/v1/manifest", "/api/v1/settings"] {
        app.get(path).await.assert_not_found();
    }
}

#[laravel::test(app = app_flagged_on_sqlite)]
async fn the_flag_alone_does_not_mount_the_api_on_sqlite(app: Application) {
    app.get("/api/v1/entries").await.assert_not_found();
    app.get("/healthz").await.assert_ok();
}

// The API itself, mounted on the in-memory SQLite test database with `for_tests` (the adapter
// uses only portable queries; PostgreSQL is covered by scripts/managed-smoke.sh).

use app::presets::{self, Preset};
use laravel::db::{self, values};

fn managed(preset: &str) -> Application {
    app::testing::preset(preset)
        .with_providers(|providers| {
            providers.add(managed::ManagedServiceProvider::for_tests(
                app::managed_site,
            ));
        })
        .create()
}

fn blog() -> Application {
    managed("blog")
}

fn corporate() -> Application {
    managed("corporate")
}

async fn draft(table: &str) {
    db::table(table)
        .insert(values! {
            id: "01TESTDRAFT000000000000000",
            title: "Hidden draft",
            slug: "hidden-draft",
            status: "draft",
            created_at: "2026-01-01T00:00:00Z",
            updated_at: "2026-01-01T00:00:00Z",
        })
        .await
        .expect("draft");
}

async fn token(scopes: &[&str]) -> String {
    let scopes: Vec<String> = scopes.iter().map(|s| (*s).to_owned()).collect();
    let (secret, _) = managed::issue("test", &scopes, 1)
        .await
        .expect("db")
        .expect("issued");
    secret
}

#[laravel::test(app = blog)]
async fn blog_posts_are_entries_and_drafts_need_a_token(app: Application) {
    presets::seed(Preset::Blog).await.expect("seed");
    draft("posts").await;

    let list = app.get("/api/v1/entries?kind=post").await;
    list.assert_ok();
    let body: serde_json::Value = list.json();
    let total = body["total"].as_u64().expect("total");
    assert!(total > 0);
    for e in body["data"].as_array().expect("data") {
        assert_eq!(e["status"], "published");
        assert_eq!(e["locale"], "en");
        assert_eq!(e["kind"], "post");
        assert_eq!(e["format"], "markdown");
        assert!(
            e["metadata"]["url"]["value"]
                .as_str()
                .expect("url")
                .starts_with("/posts/")
        );
    }
    app.get("/api/v1/entries/01TESTDRAFT000000000000000")
        .await
        .assert_not_found();

    let secret = token(&["entries:read"]).await;
    let all: serde_json::Value = app
        .get("/api/v1/entries?kind=post")
        .token(&secret)
        .await
        .json();
    assert_eq!(all["total"].as_u64(), Some(total + 1));
    app.get("/api/v1/entries/01TESTDRAFT000000000000000")
        .token(&secret)
        .await
        .assert_ok();

    // Without comments:read: approved comments only.
    let comments: serde_json::Value = app.get("/api/v1/comments").await.json();
    assert!(
        comments["data"]
            .as_array()
            .expect("data")
            .iter()
            .all(|c| c["status"] == "approved")
    );
    let taxonomies: serde_json::Value = app.get("/api/v1/taxonomies").await.json();
    assert_eq!(taxonomies["data"].as_array().map(Vec::len), Some(2));
    let tags: serde_json::Value = app.get("/api/v1/terms?taxonomy=tag").await.json();
    assert!(tags["total"].as_u64() > Some(0));
    let manifest: serde_json::Value = app.get("/api/v1/manifest").await.json();
    assert_eq!(manifest["name"], "Fasty Blog");
    assert_eq!(manifest["resources"][0]["record"]["id"], "post");
}

#[laravel::test(app = blog)]
async fn tokens_are_checked_revoked_and_scoped(app: Application) {
    app.get("/api/v1/entries")
        .token("bty_nope")
        .await
        .assert_unauthorized();
    app.get("/api/v1/entries")
        .header("authorization", "Basic abc")
        .await
        .assert_unauthorized();
    app.get("/api/v1/tokens").await.assert_unauthorized();

    let reader = token(&["entries:read"]).await;
    app.get("/api/v1/tokens")
        .token(&reader)
        .await
        .assert_forbidden();

    let admin = token(&["tokens:write"]).await;
    let listed: serde_json::Value = app.get("/api/v1/tokens").token(&admin).await.json();
    let first = &listed["data"][0];
    assert!(first.get("token_hash").is_none());
    assert!(
        first["prefix"]
            .as_str()
            .expect("prefix")
            .starts_with("bty_")
    );

    let all = managed::list().await.expect("list");
    let id = all
        .iter()
        .find(|t| t.scopes == ["entries:read"])
        .expect("reader")
        .id
        .clone();
    assert!(managed::revoke(&id).await.expect("revoke"));
    assert!(!managed::revoke(&id).await.expect("revoke again"));
    app.get("/api/v1/entries")
        .token(&reader)
        .await
        .assert_unauthorized();
}

#[laravel::test(app = corporate)]
async fn corporate_pages_services_cases_and_the_menu(app: Application) {
    presets::seed(Preset::Corporate).await.expect("seed");
    for kind in ["page", "service", "case"] {
        let list: serde_json::Value = app.get(format!("/api/v1/entries?kind={kind}")).await.json();
        assert!(list["total"].as_u64() > Some(0), "{kind}");
    }
    let posts: serde_json::Value = app.get("/api/v1/entries?kind=post").await.json();
    assert_eq!(posts["total"], 0);
    let menu: serde_json::Value = app.get("/api/v1/menus/primary").await.json();
    assert!(!menu["items"].as_array().expect("items").is_empty());
    app.get("/api/v1/menus/footer").await.assert_not_found();
    let settings: serde_json::Value = app.get("/api/v1/settings").await.json();
    assert_eq!(settings["title"], "Fasty Studio");
    let paged: serde_json::Value = app.get("/api/v1/entries?per_page=1&page=2").await.json();
    assert_eq!(paged["per_page"], 1);
    assert_eq!(paged["data"].as_array().map(Vec::len), Some(1));
    app.get("/api/v1/entries?locale=de").await.assert_ok();
    app.get("/api/v1/dictionary?locale=de")
        .await
        .assert_not_found();
    let openapi: serde_json::Value = app.get("/api/v1/openapi.json").await.json();
    assert!(openapi["paths"]["/entries"].is_object());
}
