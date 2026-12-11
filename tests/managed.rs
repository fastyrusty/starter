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

#[cfg(any(feature = "blog", feature = "corporate"))]
use app::presets::{self, Preset};
#[cfg(feature = "blog")]
use laravel::db::{self, values};

#[cfg(any(feature = "blog", feature = "corporate"))]
fn managed(preset: &str) -> Application {
    app::testing::preset(preset)
        .with_providers(|providers| {
            providers.add(managed::ManagedServiceProvider::for_tests(
                app::managed_site,
            ));
        })
        .create()
}

#[cfg(feature = "blog")]
fn blog() -> Application {
    managed("blog")
}

#[cfg(feature = "corporate")]
fn corporate() -> Application {
    managed("corporate")
}

#[cfg(feature = "blog")]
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

#[cfg(any(feature = "blog", feature = "corporate"))]
async fn token(scopes: &[&str]) -> String {
    let scopes: Vec<String> = scopes.iter().map(|s| (*s).to_owned()).collect();
    let (secret, _) = managed::issue("test", &scopes, 1)
        .await
        .expect("db")
        .expect("issued");
    secret
}

#[cfg(feature = "blog")]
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

#[cfg(feature = "blog")]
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

    // REST: issue and revoke (tokens:write only), the same answers as the Go starter.
    app.post("/api/v1/tokens")
        .json(serde_json::json!({"name": "x", "scopes": ["entries:read"]}))
        .await
        .assert_unauthorized();
    let writer = token(&["entries:write"]).await;
    app.post("/api/v1/tokens")
        .token(&writer)
        .json(serde_json::json!({"name": "x", "scopes": ["entries:read"]}))
        .await
        .assert_forbidden();
    app.post("/api/v1/tokens")
        .token(&admin)
        .json(serde_json::json!({"name": "bad", "scopes": ["root"]}))
        .await
        .assert_status(422);
    let issued = app
        .post("/api/v1/tokens")
        .token(&admin)
        .json(serde_json::json!({"name": "rest reader", "scopes": ["entries:read"], "days": 7}))
        .await;
    issued.assert_status(201);
    let issued: serde_json::Value = issued.json();
    let secret = issued["token"].as_str().expect("token").to_owned();
    let rid = issued["record"]["id"].as_str().expect("id").to_owned();
    assert!(issued["record"].get("token_hash").is_none());
    app.get("/api/v1/entries?status=draft")
        .token(&secret)
        .await
        .assert_ok();
    app.delete(format!("/api/v1/tokens/{rid}"))
        .token(&writer)
        .await
        .assert_forbidden();
    app.delete(format!("/api/v1/tokens/{rid}"))
        .token(&admin)
        .await
        .assert_status(204);
    app.delete(format!("/api/v1/tokens/{rid}"))
        .token(&admin)
        .await
        .assert_not_found();
    app.get("/api/v1/entries")
        .token(&secret)
        .await
        .assert_unauthorized();
}

#[cfg(feature = "corporate")]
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
    // The ui8kit/contract documents: servers /api/v1, the order routes only with the commerce
    // feature, the implemented MCP tools.
    assert_eq!(openapi["servers"], serde_json::json!([{"url": "/api/v1"}]));
    assert_eq!(
        openapi["paths"].get("/orders").is_some(),
        cfg!(feature = "commerce")
    );
    assert_eq!(
        openapi["paths"]["/media"]["get"]["operationId"],
        "listMedia"
    );
    let tools: serde_json::Value = app.get("/api/v1/mcp-tools.json").await.json();
    assert_eq!(
        tools["tools"].as_array().map(Vec::len),
        Some(managed::tools().len())
    );
    assert!(tools.get("proposed").is_none());
    app.get("/api/v1/mcp-tools.json")
        .token("bty_nope")
        .await
        .assert_unauthorized();
}

// Writes (REST): entries, terms, comments, settings, the menu and the revisions every save keeps.

#[cfg(feature = "blog")]
fn strict_blog() -> Application {
    app::testing::preset("blog")
        .with_env("BUILDY_STRICT_VERSIONS", "1")
        .with_providers(|providers| {
            providers.add(managed::ManagedServiceProvider::for_tests(
                app::managed_site,
            ));
        })
        .create()
}

#[cfg(any(feature = "blog", feature = "corporate"))]
const WRITER: &[&str] = &[
    "entries:read",
    "entries:write",
    "terms:write",
    "comments:read",
    "comments:write",
    "settings:write",
    "menus:write",
    "revisions:read",
];

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn entry_writes_bump_versions_and_keep_revisions(app: Application) {
    presets::seed(Preset::Blog).await.expect("seed");
    let secret = token(WRITER).await;
    let reader = token(&["entries:read"]).await;

    // No token: 401. A token without the scope: 403.
    app.post("/api/v1/entries")
        .json(serde_json::json!({"kind": "post", "title": "x"}))
        .await
        .assert_unauthorized();
    app.post("/api/v1/entries")
        .token(&reader)
        .json(serde_json::json!({"kind": "post", "title": "x"}))
        .await
        .assert_forbidden();

    // Create: a draft by default, slug from the title, version 1.
    let created = app
        .post("/api/v1/entries")
        .token(&secret)
        .header("x-buildy-source", "agent")
        .json(serde_json::json!({"kind": "post", "title": "Hello Managed", "content": "  Body  "}))
        .await;
    created.assert_status(201);
    let e: serde_json::Value = created.json();
    let id = e["id"].as_str().expect("id").to_owned();
    assert_eq!(e["status"], "draft");
    assert_eq!(e["slug"], "hello-managed");
    assert_eq!(e["version"], 1);
    assert_eq!(e["content"], "Body");

    // The same title again gets a free slug.
    let again: serde_json::Value = app
        .post("/api/v1/entries")
        .token(&secret)
        .json(serde_json::json!({"kind": "post", "title": "Hello Managed"}))
        .await
        .json();
    assert_eq!(again["slug"], "hello-managed-2");

    // Update: only the fields sent change; publishing sets published_at; the version bumps.
    let updated = app
        .put(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .json(
            serde_json::json!({"status": "published", "excerpt": "Short", "pinned": true,
            "metadata": {"author": {"value": "Ann"}}}),
        )
        .await;
    updated.assert_ok();
    let e: serde_json::Value = updated.json();
    assert_eq!(e["version"], 2);
    assert_eq!(e["status"], "published");
    assert_eq!(e["title"], "Hello Managed");
    assert_eq!(e["pinned"], true);
    assert_eq!(e["metadata"]["author"]["value"], "Ann");
    assert!(!e["published_at"].as_str().unwrap_or("").is_empty());
    // It is public now.
    app.get(format!("/api/v1/entries/{id}")).await.assert_ok();

    // Refusals change nothing.
    for (body, field) in [
        (serde_json::json!({"title": " "}), "title"),
        (serde_json::json!({"slug": "Bad Slug"}), "slug"),
        (serde_json::json!({"status": "weird"}), "status"),
        (serde_json::json!({"nope": 1}), "nope"),
        (serde_json::json!({"kind": "page"}), "kind"),
        (
            serde_json::json!({"terms": [{"taxonomy": "tag", "term_id": "missing"}]}),
            "terms",
        ),
        (
            serde_json::json!({"metadata": {"zzz": {"value": 1}}}),
            "metadata.zzz",
        ),
    ] {
        let res = app
            .put(format!("/api/v1/entries/{id}"))
            .token(&secret)
            .json(body)
            .await;
        res.assert_status(422);
        assert_eq!(res.json()["field"], field);
    }
    let still: serde_json::Value = app.get(format!("/api/v1/entries/{id}")).await.json();
    assert_eq!(still["version"], 2);

    // Terms on a post.
    let tag: serde_json::Value = app
        .post("/api/v1/terms")
        .token(&secret)
        .json(serde_json::json!({"taxonomy_id": "tag", "name": "Fresh Tag", "description": "dropped"}))
        .await
        .json();
    let tag_id = tag["id"].as_str().expect("tag").to_owned();
    assert_eq!(tag["slug"], "fresh-tag");
    let tagged: serde_json::Value = app
        .patch(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .json(serde_json::json!({"terms": [{"taxonomy": "tag", "term_id": tag_id}]}))
        .await
        .json();
    assert_eq!(tagged["terms"][0]["term_id"], tag_id.as_str());
    assert_eq!(tagged["version"], 3);

    // Revisions: created, updated (x2), newest first, with the source in the reason.
    let revs: serde_json::Value = app
        .get(format!("/api/v1/revisions?entry_id={id}"))
        .token(&secret)
        .await
        .json();
    assert_eq!(revs["total"], 3);
    assert_eq!(revs["data"][0]["version"], 3);
    assert_eq!(revs["data"][2]["reason"], "created via agent");
    assert_eq!(revs["data"][2]["snapshot"]["title"], "Hello Managed");
    let rid = revs["data"][0]["id"].as_str().expect("revision id");
    app.get(format!("/api/v1/revisions/{rid}"))
        .token(&secret)
        .await
        .assert_ok();
    app.get("/api/v1/revisions").await.assert_unauthorized();
    app.get("/api/v1/revisions")
        .token(&reader)
        .await
        .assert_forbidden();

    // Delete: gone, the last snapshot stays.
    app.delete(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .await
        .assert_status(204);
    app.get(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .await
        .assert_not_found();
    app.delete(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .await
        .assert_not_found();
    let revs: serde_json::Value = app
        .get(format!("/api/v1/revisions?entry_id={id}"))
        .token(&secret)
        .await
        .json();
    assert_eq!(revs["total"], 4);
    assert_eq!(revs["data"][0]["reason"], "deleted via api");
}

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn terms_comments_and_settings_are_writable(app: Application) {
    presets::seed(Preset::Blog).await.expect("seed");
    let secret = token(WRITER).await;

    let cat: serde_json::Value = app
        .post("/api/v1/terms")
        .token(&secret)
        .json(serde_json::json!({"taxonomy_id": "category", "name": "Notes", "description": "Short notes"}))
        .await
        .json();
    let cid = cat["id"].as_str().expect("id").to_owned();
    assert_eq!(cat["description"], "Short notes");
    let renamed: serde_json::Value = app
        .put(format!("/api/v1/terms/{cid}"))
        .token(&secret)
        .json(serde_json::json!({"name": "Notes & Links"}))
        .await
        .json();
    assert_eq!(renamed["version"], 2);
    assert_eq!(renamed["slug"], cat["slug"]);
    app.post("/api/v1/terms")
        .token(&secret)
        .json(serde_json::json!({"taxonomy_id": "nope", "name": "x"}))
        .await
        .assert_status(422);
    app.delete(format!("/api/v1/terms/{cid}"))
        .token(&secret)
        .await
        .assert_status(204);
    app.get(format!("/api/v1/terms/{cid}"))
        .await
        .assert_not_found();

    // Comments: moderate and edit.
    let all: serde_json::Value = app.get("/api/v1/comments").token(&secret).await.json();
    let comment = all["data"][0]["id"].as_str().expect("comment").to_owned();
    let held: serde_json::Value = app
        .put(format!("/api/v1/comments/{comment}"))
        .token(&secret)
        .json(serde_json::json!({"status": "hold"}))
        .await
        .json();
    assert_eq!(held["status"], "hold");
    assert_eq!(held["version"], 2);
    let public: serde_json::Value = app.get("/api/v1/comments").await.json();
    assert!(
        public["data"]
            .as_array()
            .expect("data")
            .iter()
            .all(|c| c["id"] != comment.as_str())
    );
    app.put(format!("/api/v1/comments/{comment}"))
        .token(&secret)
        .json(serde_json::json!({"status": "bogus"}))
        .await
        .assert_status(422);

    // Settings: the description; the title is the site name.
    let s: serde_json::Value = app
        .put("/api/v1/settings")
        .token(&secret)
        .json(serde_json::json!({"description": "A managed blog"}))
        .await
        .json();
    assert_eq!(s["description"], "A managed blog");
    app.put("/api/v1/settings")
        .token(&secret)
        .json(serde_json::json!({"title": "Other"}))
        .await
        .assert_status(422);
    let s: serde_json::Value = app.get("/api/v1/settings").await.json();
    assert_eq!(s["description"], "A managed blog");
}

#[cfg(feature = "blog")]
#[laravel::test(app = strict_blog)]
async fn strict_mode_refuses_a_stale_version_with_the_diff(app: Application) {
    presets::seed(Preset::Blog).await.expect("seed");
    let secret = token(WRITER).await;
    let created = app
        .post("/api/v1/entries")
        .token(&secret)
        .json(serde_json::json!({"kind": "post", "title": "Versioned"}))
        .await;
    created.assert_status(201);
    assert_eq!(created.header("x-buildy-conflict-policy"), Some("strict"));
    assert_eq!(created.header("etag"), Some("W/\"1\""));
    let id = created.json()["id"].as_str().expect("id").to_owned();
    app.put(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .json(serde_json::json!({"version": 1, "title": "Second"}))
        .await
        .assert_ok();
    let stale = app
        .put(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .json(serde_json::json!({"version": 1, "title": "Third"}))
        .await;
    stale.assert_status(409);
    let body = stale.json();
    assert_eq!(body["error"], "conflict");
    assert_eq!(body["details"]["current_version"], 2);
    assert_eq!(body["details"]["diff"]["title"]["current"], "Second");
    app.put(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .header("if-match", "W/\"1\"")
        .json(serde_json::json!({"title": "Third"}))
        .await
        .assert_status(409);
    app.put(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .header("if-match", "2")
        .json(serde_json::json!({"title": "Third"}))
        .await
        .assert_ok();
}

#[cfg(feature = "corporate")]
#[laravel::test(app = corporate)]
async fn the_primary_menu_and_page_order_are_writable(app: Application) {
    presets::seed(Preset::Corporate).await.expect("seed");
    let secret = token(WRITER).await;
    let pages: serde_json::Value = app
        .get("/api/v1/entries?kind=page")
        .token(&secret)
        .await
        .json();
    let ids: Vec<String> = pages["data"]
        .as_array()
        .expect("pages")
        .iter()
        .map(|p| p["id"].as_str().expect("id").to_owned())
        .collect();
    assert!(ids.len() >= 2);
    let items: Vec<serde_json::Value> = ids
        .iter()
        .rev()
        .take(2)
        .map(|id| serde_json::json!({"target": {"kind": "page", "id": id}}))
        .collect();
    let menu: serde_json::Value = app
        .put("/api/v1/menus/primary")
        .token(&secret)
        .json(serde_json::json!({"items": items}))
        .await
        .json();
    assert_eq!(menu["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        menu["items"][0]["target"]["id"],
        ids[ids.len() - 1].as_str()
    );
    app.put("/api/v1/menus/primary")
        .token(&secret)
        .json(serde_json::json!({"items": [{"target": {"kind": "page", "id": "ghost"}}]}))
        .await
        .assert_status(422);
    app.put("/api/v1/menus/footer")
        .token(&secret)
        .json(serde_json::json!({"items": []}))
        .await
        .assert_not_found();

    // A service: create with price and order.
    let svc: serde_json::Value = app
        .post("/api/v1/entries")
        .token(&secret)
        .json(serde_json::json!({"kind": "service", "title": "Audit", "status": "published", "excerpt": "We look",
            "order": 9, "metadata": {"price_from_cents": {"value": 1500}, "icon": {"value": "eye"}}}))
        .await
        .json();
    assert_eq!(svc["kind"], "service");
    assert_eq!(svc["order"], 9);
    assert_eq!(svc["metadata"]["price_from_cents"]["value"], 1500);
    assert_eq!(svc["excerpt"], "We look");
    // A blog-only kind is not writable on this site.
    app.post("/api/v1/entries")
        .token(&secret)
        .json(serde_json::json!({"kind": "post", "title": "No"}))
        .await
        .assert_status(422);
}

// Media upload and the site graph.

#[cfg(feature = "blog")]
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\nIDATx\x9cc\0\x01\0\0\x05\0\x01\r\n-\xb4\0\0\0\0IEND\xaeB`\x82";

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn images_upload_as_json_or_multipart_and_are_listed(app: Application) {
    let secret = token(&["media:write", "entries:read", "entries:write"]).await;
    let reader = token(&["revisions:read"]).await;
    app.post("/api/v1/media")
        .json(serde_json::json!({"filename": "a.png", "data": "x"}))
        .await
        .assert_unauthorized();
    app.post("/api/v1/media")
        .token(&reader)
        .json(serde_json::json!({"filename": "a.png", "data": "x"}))
        .await
        .assert_forbidden();

    let data = managed::encode_base64(PNG);
    let up = app
        .post("/api/v1/media")
        .token(&secret)
        .json(serde_json::json!({"filename": "dot.png", "data": data, "alt": "A dot"}))
        .await;
    up.assert_status(201);
    let m: serde_json::Value = up.json();
    assert_eq!(m["mime"], "image/png");
    assert_eq!(m["alt"], "A dot");
    let url = m["url"].as_str().expect("url").to_owned();
    assert!(url.starts_with("/media/") && url.ends_with(".png"));
    assert_eq!(m["markdown"], format!("![A dot]({url})"));
    // media.schema.json: the pixel size from the header, and when it was uploaded.
    assert_eq!(
        (m["width"].as_i64(), m["height"].as_i64()),
        (Some(1), Some(1))
    );
    assert!(m["created_at"].as_str().is_some_and(|t| t.ends_with('Z')));
    // The file is served publicly.
    app.get(&url).await.assert_ok();

    // Multipart: the file field and alt.
    let mp = app
        .post("/api/v1/media")
        .token(&secret)
        .attach(
            "file",
            laravel::http::client::Attachment::from_data(PNG.to_vec(), "multi.png"),
        )
        .form(serde_json::json!({"alt": "Multi"}))
        .await;
    mp.assert_status(201);
    let mm: serde_json::Value = mp.json();
    assert_eq!(mm["alt"], "Multi");
    assert_eq!(mm["mime"], "image/png");

    // Not an image, bad base64, empty.
    for (body, status) in [
        (
            serde_json::json!({"filename": "x.txt", "data": managed::encode_base64(b"hello")}),
            415,
        ),
        (serde_json::json!({"filename": "x.png", "data": "!!!"}), 422),
        (serde_json::json!({"filename": "x.png", "data": ""}), 422),
        (serde_json::json!({"nope": 1}), 422),
    ] {
        app.post("/api/v1/media")
            .token(&secret)
            .json(body)
            .await
            .assert_status(status);
    }

    let list: serde_json::Value = app.get("/api/v1/media?q=dot").token(&secret).await.json();
    assert_eq!(list["total"], 1);
    assert_eq!(list["data"][0]["url"], url.as_str());
    assert_eq!(list["data"][0]["width"], 1);
    assert_eq!(list["data"][0]["created_at"], m["created_at"]);
    let all: serde_json::Value = app.get("/api/v1/media").token(&secret).await.json();
    assert_eq!(all["total"], 2);
    app.get("/api/v1/media").await.assert_unauthorized();
}

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn the_graph_links_routes_types_entries_terms_and_links(app: Application) {
    presets::seed(Preset::Blog).await.expect("seed");
    let secret = token(&["graph:read", "entries:read", "entries:write"]).await;
    app.get("/api/v1/graph").await.assert_unauthorized();
    app.get("/api/v1/graph")
        .token(&token(&["entries:read"]).await)
        .await
        .assert_forbidden();

    let first: serde_json::Value = app.get("/api/v1/entries?kind=post").await.json();
    let target_slug = first["data"][0]["slug"].as_str().expect("slug").to_owned();
    let target_id = first["data"][0]["id"].as_str().expect("id").to_owned();
    let created: serde_json::Value = app
        .post("/api/v1/entries")
        .token(&secret)
        .json(
            serde_json::json!({"kind": "post", "title": "Linker", "status": "published",
            "content": format!("read [this](/posts/{target_slug}) and [x](/nowhere)")}),
        )
        .await
        .json();
    let linker = created["id"].as_str().expect("id").to_owned();

    let g: serde_json::Value = app.get("/api/v1/graph").token(&secret).await.json();
    let nodes = g["nodes"].as_array().expect("nodes");
    let edges = g["edges"].as_array().expect("edges");
    assert!(
        nodes
            .iter()
            .any(|n| n["id"] == "route:/" && n["type"] == "route")
    );
    assert!(
        nodes
            .iter()
            .any(|n| n["id"] == "type:post" && n["type"] == "type")
    );
    assert!(
        nodes
            .iter()
            .any(|n| n["id"] == target_id.as_str() && n["type"] == "entry")
    );
    assert!(nodes.iter().any(|n| n["type"] == "term"));
    let has = |s: &str, t: &str, k: &str| {
        edges
            .iter()
            .any(|e| e["source"] == s && e["target"] == t && e["kind"] == k)
    };
    assert!(has("type:post", &target_id, "type"));
    assert!(has("route:/", &target_id, "parent"));
    assert!(has(&linker, &target_id, "link"));
    assert!(
        edges
            .iter()
            .any(|e| e["kind"] == "category" || e["kind"] == "tag")
    );
    assert_eq!(g["stats"]["nodes"], nodes.len());
    assert_eq!(g["stats"]["edges"], edges.len());
    // Edges only join nodes that exist.
    for e in edges {
        for end in ["source", "target"] {
            assert!(nodes.iter().any(|n| n["id"] == e[end]), "dangling {e}");
        }
    }
}

// /mcp.

#[cfg(feature = "blog")]
async fn rpc(
    app: &Application,
    tok: Option<&str>,
    body: serde_json::Value,
) -> (u16, serde_json::Value) {
    let mut req = app.post("/mcp").json(body);
    if let Some(t) = tok {
        req = req.token(t);
    }
    let res = req.await;
    let status = res.status();
    let text = res.text();
    (
        status.as_u16(),
        serde_json::from_str(&text).unwrap_or(serde_json::Value::Null),
    )
}

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn mcp_speaks_json_rpc_with_the_same_scopes_as_the_api(app: Application) {
    use serde_json::json;
    presets::seed(Preset::Blog).await.expect("seed");
    // No token: 401; GET and DELETE: 405.
    let (code, _) = rpc(
        &app,
        None,
        json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}),
    )
    .await;
    assert_eq!(code, 401);
    app.get("/mcp").await.assert_status(405);
    app.delete("/mcp").await.assert_status(405);
    let (code, _) = rpc(
        &app,
        Some("bty_nope"),
        json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}),
    )
    .await;
    assert_eq!(code, 401);

    let reader = token(&["entries:read"]).await;
    let (_, init) = rpc(
        &app,
        Some(&reader),
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}),
    )
    .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(init["result"]["serverInfo"]["name"], "buildy-site");
    // Unknown versions get the newest.
    let (_, init) = rpc(
        &app,
        Some(&reader),
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "1999"}}),
    )
    .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");

    // tools/list shows only what the token's scopes allow.
    let (_, list) = rpc(
        &app,
        Some(&reader),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    )
    .await;
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| t["name"].as_str().expect("name"))
        .collect();
    assert!(names.contains(&"list_entries") && names.contains(&"list_media"));
    assert!(!names.contains(&"create_entry") && !names.contains(&"get_graph"));
    let all = token(managed::SCOPES).await;
    let (_, list) = rpc(
        &app,
        Some(&all),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    )
    .await;
    assert_eq!(
        list["result"]["tools"].as_array().map(Vec::len),
        Some(managed::tools().len())
    );

    // A write tool without its scope is a tool error, not a transport error.
    let (code, res) = rpc(
        &app,
        Some(&reader),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {"name": "create_entry", "arguments": {"entry": {"kind": "post", "title": "x"}}}}),
    )
    .await;
    assert_eq!(code, 200);
    assert_eq!(res["result"]["isError"], true);
    assert_eq!(res["result"]["structuredContent"]["error"], "forbidden");

    // Create, read, update, revisions, delete through tools.
    let call = |id: i64, name: &str, args: serde_json::Value| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}});
    let (_, created) = rpc(
        &app,
        Some(&all),
        call(
            4,
            "create_entry",
            json!({"entry": {"kind": "post", "title": "From MCP", "content": "hi"}}),
        ),
    )
    .await;
    assert_eq!(created["result"]["isError"], serde_json::Value::Null);
    let e = &created["result"]["structuredContent"];
    assert_eq!(e["status"], "draft");
    assert_eq!(e["version"], 1);
    let id = e["id"].as_str().expect("id").to_owned();
    let (_, got) = rpc(&app, Some(&all), call(5, "get_entry", json!({"id": id}))).await;
    assert_eq!(got["result"]["structuredContent"]["title"], "From MCP");
    let (_, upd) = rpc(
        &app,
        Some(&all),
        call(
            6,
            "update_entry",
            json!({"id": id, "entry": {"status": "published"}}),
        ),
    )
    .await;
    assert_eq!(upd["result"]["structuredContent"]["version"], 2);
    let (_, revs) = rpc(
        &app,
        Some(&all),
        call(7, "list_revisions", json!({"entry_id": id})),
    )
    .await;
    assert_eq!(revs["result"]["structuredContent"]["total"], 2);
    assert_eq!(
        revs["result"]["structuredContent"]["data"][1]["reason"],
        "created via mcp"
    );
    let (_, bad) = rpc(
        &app,
        Some(&all),
        call(
            8,
            "update_entry",
            json!({"id": id, "entry": {"status": "weird"}}),
        ),
    )
    .await;
    assert_eq!(bad["result"]["isError"], true);
    assert_eq!(bad["result"]["structuredContent"]["field"], "status");
    let (_, missing) = rpc(
        &app,
        Some(&all),
        call(9, "get_entry", json!({"id": "ghost"})),
    )
    .await;
    assert_eq!(missing["result"]["structuredContent"]["error"], "not_found");
    let (_, del) = rpc(
        &app,
        Some(&all),
        call(10, "delete_entry", json!({"id": id})),
    )
    .await;
    assert_eq!(del["result"]["structuredContent"]["deleted"], id.as_str());
    let (_, graph) = rpc(&app, Some(&all), call(11, "get_graph", json!({}))).await;
    assert!(graph["result"]["structuredContent"]["stats"]["nodes"].as_u64() > Some(1));
    let (_, tax) = rpc(&app, Some(&all), call(12, "list_taxonomies", json!({}))).await;
    assert_eq!(
        tax["result"]["structuredContent"]["data"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );

    // Protocol errors, notifications and batches.
    let (_, e) = rpc(
        &app,
        Some(&all),
        json!({"jsonrpc": "2.0", "id": 20, "method": "nope"}),
    )
    .await;
    assert_eq!(e["error"]["code"], -32601);
    let (_, e) = rpc(&app, Some(&all), call(21, "no_such_tool", json!({}))).await;
    assert_eq!(e["error"]["code"], -32602);
    let (code, _) = rpc(
        &app,
        Some(&all),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .await;
    assert_eq!(code, 202);
    let (_, batch) = rpc(
        &app,
        Some(&all),
        json!([{"jsonrpc": "2.0", "id": 1, "method": "ping"}, {"jsonrpc": "2.0", "method": "notifications/initialized"},
               {"jsonrpc": "2.0", "id": 2, "method": "ping"}]),
    )
    .await;
    assert_eq!(batch.as_array().map(Vec::len), Some(2));

    // A page of another origin is refused.
    let res = app
        .post("/mcp")
        .token(&all)
        .header("origin", "https://evil.example")
        .json(json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
        .await;
    res.assert_forbidden();
}

// The tools of contract 0.3.0: content types, restore_revision, delete_media, one settings key.
#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn mcp_serves_content_types_restore_media_and_single_settings(app: Application) {
    use serde_json::{Value, json};
    presets::seed(Preset::Blog).await.expect("seed");
    let all = token(managed::SCOPES).await;
    let mut n = 100;
    let mut call = async |name: &str, args: Value| -> Value {
        n += 1;
        let (code, res) = rpc(
            &app,
            Some(&all),
            json!({"jsonrpc": "2.0", "id": n, "method": "tools/call", "params": {"name": name, "arguments": args}}),
        )
        .await;
        assert_eq!(code, 200, "{name}");
        res["result"].clone()
    };
    let t = call(
        "create_content_type",
        json!({"name": "Recipes", "slug": "recipes", "fields": [{"name": "title", "type": "text", "required": true}]}),
    )
    .await;
    assert_eq!(t["isError"], Value::Null, "{t}");
    assert_eq!(t["structuredContent"]["slug"], "recipes");
    let list = call("list_content_types", json!({})).await;
    assert_eq!(
        list["structuredContent"]["data"].as_array().map(Vec::len),
        Some(1)
    );
    let upd = call(
        "update_content_type",
        json!({"id": "recipes", "name": "Dishes"}),
    )
    .await;
    assert_eq!(upd["structuredContent"]["name"], "Dishes", "{upd}");
    let got = call("get_content_type", json!({"id": "recipes"})).await;
    assert_eq!(got["structuredContent"]["name"], "Dishes");
    let del = call("delete_content_type", json!({"id": "recipes"})).await;
    assert_eq!(del["structuredContent"]["deleted"], "recipes");
    let gone = call("get_content_type", json!({"id": "recipes"})).await;
    assert_eq!(gone["structuredContent"]["error"], "not_found");

    let set = call("set_setting", json!({"key": "tagline", "value": "Fresh"})).await;
    assert_eq!(set["structuredContent"]["value"], "Fresh", "{set}");
    let got = call("get_setting", json!({"key": "tagline"})).await;
    assert_eq!(got["structuredContent"]["value"], "Fresh");
    let title = call("set_setting", json!({"key": "title", "value": "x"})).await;
    assert_eq!(title["isError"], true);
    let missing = call("get_setting", json!({"key": "nope"})).await;
    assert_eq!(missing["structuredContent"]["error"], "not_found");

    let e = call(
        "create_entry",
        json!({"entry": {"kind": "post", "title": "Restore me"}}),
    )
    .await;
    let id = e["structuredContent"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let revs = call("list_revisions", json!({"entry_id": id})).await;
    let rev = revs["structuredContent"]["data"][0]["id"]
        .as_str()
        .expect("revision")
        .to_owned();
    call("delete_entry", json!({"id": id})).await;
    let back = call("restore_revision", json!({"id": rev})).await;
    assert_eq!(back["structuredContent"]["id"], id.as_str(), "{back}");
    assert_eq!(back["structuredContent"]["title"], "Restore me");

    let media = call("delete_media", json!({"id": "ghost"})).await;
    assert_eq!(media["structuredContent"]["error"], "not_found");
}

// An agent that sends no JSON content type (urllib does that) still gets its answer.
#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn mcp_reads_a_body_without_a_json_content_type(app: Application) {
    let t = token(&["entries:read"]).await;
    let res = app
        .post("/mcp")
        .token(&t)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#)
        .await;
    res.assert_ok();
    assert_eq!(res.json()["result"], serde_json::json!({}));
}

// Content types, restore, media delete and settings keys (the API gaps a headless site needs:
// everything the panel does is reachable with a token).

#[cfg(feature = "blog")]
fn revisions_of(v: &serde_json::Value) -> Vec<(String, i64, String)> {
    v["data"]
        .as_array()
        .expect("data")
        .iter()
        .map(|r| {
            (
                r["id"].as_str().unwrap_or_default().to_owned(),
                r["version"].as_i64().unwrap_or(0),
                r["reason"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn content_types_and_their_records_are_written_through_the_api(app: Application) {
    use serde_json::json;
    let types = token(&["types:write", "entries:write", "revisions:read"]).await;
    let reader = token(&["types:read"]).await;
    let recipe = json!({"name": "Recipes", "slug": "recipes", "description": "Dishes",
    "fields": [
        {"name": "title", "type": "text", "required": true},
        {"name": "minutes", "label": "Minutes", "type": "number"},
        {"name": "diet", "type": "select", "options": ["vegan", "meat"]},
    ]});
    app.post("/api/v1/content-types")
        .json(recipe.clone())
        .await
        .assert_unauthorized();
    app.post("/api/v1/content-types")
        .token(&reader)
        .json(recipe.clone())
        .await
        .assert_forbidden();
    app.get("/api/v1/content-types").await.assert_unauthorized();

    let created = app
        .post("/api/v1/content-types")
        .token(&types)
        .json(recipe.clone())
        .await;
    created.assert_status(201);
    let t: serde_json::Value = created.json();
    let type_id = t["id"].as_str().expect("id").to_owned();
    assert_eq!(t["slug"], "recipes");
    assert_eq!(t["url"], "/c/recipes");
    assert_eq!(t["records"], 0);
    assert_eq!(t["fields"][1]["label"], "Minutes");
    assert_eq!(t["fields"][2]["options"][1]["value"], "meat");

    // Taken and reserved slugs, bad fields.
    for (body, field) in [
        (
            json!({"name": "Again", "slug": "recipes", "fields": [{"name": "a", "type": "text"}]}),
            "slug",
        ),
        (
            json!({"name": "Posts", "slug": "posts", "fields": [{"name": "a", "type": "text"}]}),
            "slug",
        ),
        (
            json!({"name": "Types", "slug": "types", "fields": [{"name": "a", "type": "text"}]}),
            "slug",
        ),
        (
            json!({"name": "Post", "slug": "post", "fields": [{"name": "a", "type": "text"}]}),
            "slug",
        ),
        (
            json!({"name": "Bad", "slug": "Bad Slug", "fields": [{"name": "a", "type": "text"}]}),
            "slug",
        ),
        (
            json!({"name": "X", "slug": "x-type", "fields": [{"name": "a", "type": "nope"}]}),
            "fields.0.type",
        ),
        (
            json!({"name": "X", "slug": "x-type", "fields": []}),
            "fields",
        ),
        (
            json!({"name": "X", "slug": "x-type", "fields": [{"name": "a", "type": "text"}], "nope": 1}),
            "nope",
        ),
    ] {
        let r = app
            .post("/api/v1/content-types")
            .token(&types)
            .json(body)
            .await;
        r.assert_status(422);
        assert_eq!(r.json()["field"], field);
    }

    let list: serde_json::Value = app.get("/api/v1/content-types").token(&reader).await.json();
    assert_eq!(list["data"].as_array().map(Vec::len), Some(1));
    app.get("/api/v1/content-types/recipes")
        .token(&reader)
        .await
        .assert_ok();
    let manifest: serde_json::Value = app.get("/api/v1/manifest").await.json();
    let res = manifest["resources"]
        .as_array()
        .expect("resources")
        .iter()
        .find(|r| r["record"]["id"] == "recipes")
        .expect("the type is in the manifest")
        .clone();
    assert_eq!(
        res["record"]["capabilities"],
        serde_json::json!(["read", "write"])
    );
    // Codex manifest.schema.json: Manifest and Resource take no other keys.
    let keys = |v: &serde_json::Value| {
        let mut k: Vec<String> = v.as_object().expect("object").keys().cloned().collect();
        k.sort();
        k
    };
    assert_eq!(keys(&manifest), ["name", "resources", "version"]);
    assert_eq!(keys(&res), ["record"]);
    // Codex field types (CONTENT_FIELD_MANIFEST_V1), options as {value, label}.
    let field = |id: &str| {
        res["record"]["fields"]
            .as_array()
            .and_then(|l| l.iter().find(|f| f["id"] == id))
            .cloned()
            .unwrap_or_default()
    };
    assert_eq!(field("field:minutes")["type"], "number");
    assert_eq!(field("field:diet")["type"], "select");
    assert_eq!(
        field("field:diet")["options"][1],
        json!({"value": "meat", "label": "meat"})
    );
    let by_slug: serde_json::Value = app
        .get("/api/v1/content-types/recipes")
        .token(&reader)
        .await
        .json();
    assert_eq!(by_slug["id"], type_id.as_str());

    // A record is an entry of kind = the type's slug.
    let made = app
        .post("/api/v1/entries")
        .token(&types)
        .json(json!({"kind": "recipes", "title": "Soup",
            "metadata": {"field:minutes": {"value": 20}, "field:diet": "vegan"}}))
        .await;
    made.assert_status(201);
    let e: serde_json::Value = made.json();
    let id = e["id"].as_str().expect("id").to_owned();
    assert_eq!(e["kind"], "recipes");
    assert_eq!(e["slug"], "soup");
    assert_eq!(e["status"], "draft");
    assert_eq!(e["version"], 1);
    assert_eq!(e["metadata"]["field:diet"]["value"], "vegan");
    assert_eq!(e["metadata"]["field:title"]["value"], "Soup");
    for (body, field) in [
        (
            json!({"kind": "recipes", "title": "X", "metadata": {"field:diet": "fish"}}),
            "metadata.field:diet",
        ),
        (
            json!({"kind": "recipes", "title": "X", "metadata": {"field:nope": 1}}),
            "metadata.field:nope",
        ),
        (
            json!({"kind": "recipes", "title": "X", "content": "body"}),
            "content",
        ),
        (
            json!({"kind": "recipes", "title": "X", "status": "archived"}),
            "status",
        ),
        (json!({"kind": "recipes"}), "title"),
    ] {
        let r = app.post("/api/v1/entries").token(&types).json(body).await;
        r.assert_status(422);
        assert_eq!(r.json()["field"], field);
    }

    let published: serde_json::Value = app
        .put(format!("/api/v1/entries/{id}"))
        .token(&types)
        .json(json!({"status": "published", "metadata": {"field:minutes": 25}}))
        .await
        .json();
    assert_eq!(published["version"], 2);
    assert_eq!(published["status"], "published");
    assert_eq!(published["metadata"]["field:diet"]["value"], "vegan");
    let public: serde_json::Value = app.get("/api/v1/entries?kind=recipes").await.json();
    assert_eq!(public["total"], 1);
    app.put(format!("/api/v1/entries/{id}"))
        .token(&types)
        .json(json!({"kind": "post"}))
        .await
        .assert_status(422);

    // Delete, then restore the first revision: re-created with the same id, a new version.
    app.delete(format!("/api/v1/entries/{id}"))
        .token(&types)
        .await
        .assert_status(204);
    let revs = revisions_of(
        &app.get(format!("/api/v1/revisions?entry_id={id}"))
            .token(&types)
            .await
            .json(),
    );
    assert_eq!(revs.len(), 3);
    let first = &revs[2];
    assert_eq!(first.1, 1);
    let restored = app
        .post(format!("/api/v1/revisions/{}/restore", first.0))
        .token(&types)
        .await;
    restored.assert_status(201);
    let r: serde_json::Value = restored.json();
    assert_eq!(r["id"], id.as_str());
    assert_eq!(r["version"], 4);
    assert_eq!(r["status"], "draft");
    assert_eq!(r["metadata"]["field:minutes"]["value"], 20);
    let revs = revisions_of(
        &app.get(format!("/api/v1/revisions?entry_id={id}"))
            .token(&types)
            .await
            .json(),
    );
    assert_eq!(revs[0].2, "restored via api");

    // Change and delete the type.
    let renamed: serde_json::Value = app
        .put("/api/v1/content-types/recipes")
        .token(&types)
        .json(json!({"name": "Dishes"}))
        .await
        .json();
    assert_eq!(renamed["name"], "Dishes");
    assert_eq!(renamed["fields"].as_array().map(Vec::len), Some(3));
    assert_eq!(renamed["records"], 1);
    app.delete(format!("/api/v1/content-types/{type_id}"))
        .token(&types)
        .await
        .assert_status(204);
    app.get("/api/v1/content-types/recipes")
        .token(&reader)
        .await
        .assert_not_found();
    let gone: serde_json::Value = app
        .get("/api/v1/entries?kind=recipes")
        .token(&types)
        .await
        .json();
    assert_eq!(gone["total"], 0);
}

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn a_revision_restores_a_post(app: Application) {
    use serde_json::json;
    let secret = token(&["entries:write", "revisions:read"]).await;
    let reader = token(&["entries:read", "revisions:read"]).await;
    let e: serde_json::Value = app
        .post("/api/v1/entries")
        .token(&secret)
        .json(json!({"kind": "post", "title": "First", "content": "One", "excerpt": "Short"}))
        .await
        .json();
    let id = e["id"].as_str().expect("id").to_owned();
    app.put(format!("/api/v1/entries/{id}"))
        .token(&secret)
        .json(json!({"title": "Second", "content": "Two", "excerpt": "Longer", "status": "published"}))
        .await
        .assert_ok();
    let revs = revisions_of(
        &app.get(format!("/api/v1/revisions?entry_id={id}"))
            .token(&secret)
            .await
            .json(),
    );
    let first = revs.last().expect("created").0.clone();
    app.post(format!("/api/v1/revisions/{first}/restore"))
        .token(&reader)
        .await
        .assert_forbidden();
    app.post("/api/v1/revisions/nope/restore")
        .token(&secret)
        .await
        .assert_not_found();
    let back = app
        .post(format!("/api/v1/revisions/{first}/restore"))
        .token(&secret)
        .await;
    back.assert_ok();
    assert_eq!(back.header("etag"), Some("W/\"3\""));
    let b: serde_json::Value = back.json();
    assert_eq!(b["title"], "First");
    assert_eq!(b["content"], "One");
    assert_eq!(b["excerpt"], "Short");
    assert_eq!(b["status"], "draft");
    assert_eq!(b["slug"], e["slug"]);
}

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn an_image_is_deleted_with_its_file(app: Application) {
    let secret = token(&["media:write", "entries:read"]).await;
    let reader = token(&["entries:read"]).await;
    let m: serde_json::Value = app
        .post("/api/v1/media")
        .token(&secret)
        .json(serde_json::json!({"filename": "gone.png", "data": managed::encode_base64(PNG)}))
        .await
        .json();
    let (id, url) = (
        m["id"].as_str().expect("id").to_owned(),
        m["url"].as_str().expect("url").to_owned(),
    );
    app.get(&url).await.assert_ok();
    app.delete(format!("/api/v1/media/{id}"))
        .token(&reader)
        .await
        .assert_forbidden();
    app.delete(format!("/api/v1/media/{id}"))
        .await
        .assert_unauthorized();
    app.delete(format!("/api/v1/media/{id}"))
        .token(&secret)
        .await
        .assert_status(204);
    app.get(&url).await.assert_not_found();
    let file = admin::support::media_dir().join(url.trim_start_matches("/media/"));
    assert!(!file.exists(), "{} is still there", file.display());
    app.delete(format!("/api/v1/media/{id}"))
        .token(&secret)
        .await
        .assert_not_found();
    let list: serde_json::Value = app.get("/api/v1/media?q=gone").token(&secret).await.json();
    assert_eq!(list["total"], 0);
}

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn one_settings_key_is_read_and_written(app: Application) {
    use serde_json::json;
    let secret = token(&["settings:write"]).await;
    let reader = token(&["entries:read"]).await;
    app.put("/api/v1/settings/contact_email")
        .json(json!({"value": "hello@example.com"}))
        .await
        .assert_unauthorized();
    app.put("/api/v1/settings/contact_email")
        .token(&reader)
        .json(json!({"value": "hello@example.com"}))
        .await
        .assert_forbidden();
    let put = app
        .put("/api/v1/settings/contact_email")
        .token(&secret)
        .json(json!({"value": "hello@example.com"}))
        .await;
    put.assert_ok();
    let s: serde_json::Value = put.json();
    assert_eq!(s["key"], "contact_email");
    assert_eq!(s["value"], "hello@example.com");
    let again: serde_json::Value = app
        .put("/api/v1/settings/contact_email")
        .token(&secret)
        .json(json!({"value": 42}))
        .await
        .json();
    assert_eq!(again["value"], "42");
    assert_eq!(again["version"], s["version"].as_i64().unwrap_or(0) + 1);
    let read: serde_json::Value = app
        .get("/api/v1/settings/contact_email")
        .token(&secret)
        .await
        .json();
    assert_eq!(read["value"], "42");
    app.get("/api/v1/settings/contact_email")
        .await
        .assert_unauthorized();
    app.get("/api/v1/settings/missing_key")
        .token(&secret)
        .await
        .assert_not_found();
    for (key, body) in [
        ("title", json!({"value": "New name"})),
        ("site_name", json!({"value": "New name"})),
        ("Bad-Key", json!({"value": "x"})),
        ("ok_key", json!({"value": {"a": 1}})),
        ("ok_key", json!({})),
        ("ok_key", json!({"value": "x", "extra": 1})),
    ] {
        app.put(format!("/api/v1/settings/{key}"))
            .token(&secret)
            .json(body)
            .await
            .assert_status(422);
    }
    // The description row is the same one PUT /settings changes.
    app.put("/api/v1/settings/description")
        .token(&secret)
        .json(json!({"value": "Set by key"}))
        .await
        .assert_ok();
    let site: serde_json::Value = app.get("/api/v1/settings").await.json();
    assert_eq!(site["description"], "Set by key");
    let openapi: serde_json::Value = app.get("/api/v1/openapi.json").await.json();
    for path in [
        "/settings/{key}",
        "/content-types",
        "/content-types/{id}",
        "/media/{id}",
        "/revisions/{id}/restore",
    ] {
        assert!(
            openapi["paths"].get(path).is_some(),
            "{path} in openapi.json"
        );
    }
}

// Users and roles (ui8kit/contract user.schema.json, role.schema.json): users:read only, which a
// token without a scope list does not get; never a password hash.
#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn users_and_roles_need_users_read_and_never_show_a_password_hash(app: Application) {
    db::table("admin_users")
        .insert(values! {
            id: "01TESTUSER0000000000000000",
            email: "ann@example.com",
            name: "Ann",
            role: "editor",
            provider: "local",
            password_hash: "$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA",
            created_at: "2026-01-01T00:00:00Z",
            updated_at: "2026-01-02T00:00:00Z",
        })
        .await
        .expect("user");
    for path in [
        "/api/v1/users",
        "/api/v1/users/01TESTUSER0000000000000000",
        "/api/v1/roles",
    ] {
        app.get(path).await.assert_unauthorized();
    }
    let default = token(managed::AGENT_SCOPES).await;
    app.get("/api/v1/users")
        .token(&default)
        .await
        .assert_forbidden();

    let secret = token(&["users:read"]).await;
    let list = app.get("/api/v1/users?role=editor").token(&secret).await;
    list.assert_ok();
    let text = list.text();
    assert!(!text.contains("argon2") && !text.contains("hash"), "{text}");
    let body: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(body["total"], 1);
    let ann = &body["data"][0];
    assert_eq!(ann["display_name"], "Ann");
    assert_eq!(ann["email"], "ann@example.com");
    assert_eq!(ann["roles"], serde_json::json!(["editor"]));
    assert_eq!(ann["identities"][0]["provider"], "password");
    assert_eq!(ann["updated_at"], "2026-01-02T00:00:00Z");
    app.get("/api/v1/users/01TESTUSER0000000000000000")
        .token(&secret)
        .await
        .assert_ok();
    app.get("/api/v1/users/nobody")
        .token(&secret)
        .await
        .assert_not_found();
    let roles: serde_json::Value = app.get("/api/v1/roles").token(&secret).await.json();
    let ids: Vec<&str> = roles["data"]
        .as_array()
        .expect("data")
        .iter()
        .filter_map(|r| r["id"].as_str())
        .collect();
    assert_eq!(ids, ["admin", "editor", "viewer"]);
}

// Commerce (the `commerce` feature, off by default): orders with their lines, read only, with
// orders:read; a default build has no order routes and its openapi.json lists none.
#[cfg(all(feature = "blog", not(feature = "commerce")))]
#[laravel::test(app = blog)]
async fn a_default_build_has_no_order_routes(app: Application) {
    let secret = token(managed::SCOPES).await;
    app.get("/api/v1/orders")
        .token(&secret)
        .await
        .assert_not_found();
    let doc: serde_json::Value = app.get("/api/v1/openapi.json").await.json();
    assert!(doc["paths"].get("/orders").is_none());
    assert!(!managed::SCOPES.contains(&"orders:read"));
}

#[cfg(all(feature = "blog", feature = "commerce"))]
#[laravel::test(app = blog)]
async fn commerce_orders_need_orders_read(app: Application) {
    db::table("commerce_orders")
        .insert(values! {
            id: "o1", number: "N-1", status: "paid", currency: "EUR", customer_email: "b@example.com",
            subtotal_minor: 1500, total_minor: 1500, tax_display: "inclusive",
            paid_at: "2026-12-11T10:00:00Z", created_at: "2026-12-11T09:00:00Z", updated_at: "2026-12-11T10:00:00Z",
        })
        .await
        .expect("order");
    db::table("commerce_order_lines")
        .insert(values! {
            id: "l1", order_id: "o1", product_id: "p1", title: "Kit", quantity: 3,
            unit_price_minor: 500, total_minor: 1500,
        })
        .await
        .expect("line");
    app.get("/api/v1/orders").await.assert_unauthorized();
    let other = token(&["entries:read"]).await;
    app.get("/api/v1/orders")
        .token(&other)
        .await
        .assert_forbidden();
    // A token created without a scope list (an agent token) never reads customer emails.
    assert!(!managed::AGENT_SCOPES.contains(&"orders:read"));
    let agent = token(managed::AGENT_SCOPES).await;
    for path in ["/api/v1/orders", "/api/v1/orders/N-1"] {
        app.get(path).token(&agent).await.assert_forbidden();
    }
    let (_, res) = rpc(
        &app,
        Some(&agent),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
    )
    .await;
    assert!(!res.to_string().contains("orders"));
    let secret = token(&["orders:read"]).await;
    let list: serde_json::Value = app.get("/api/v1/orders").token(&secret).await.json();
    assert_eq!(list["total"], 1);
    let o = &list["data"][0];
    assert_eq!(o["total_minor"], 1500);
    assert_eq!(o["lines"][0]["quantity"], 3);
    assert_eq!(o["lines"][0]["unit_price_minor"], 500);
    let by_number: serde_json::Value = app.get("/api/v1/orders/N-1").token(&secret).await.json();
    assert_eq!(by_number["id"], "o1");
    app.get("/api/v1/orders/none")
        .token(&secret)
        .await
        .assert_not_found();
    let doc: serde_json::Value = app.get("/api/v1/openapi.json").await.json();
    assert!(doc["paths"]["/orders/{id}"].is_object());
}
