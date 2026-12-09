//! Without the panel: a `headless` build (`--no-default-features --features headless,<preset>`)
//! and a full build with `ADMIN_ENABLED=false` both answer 404 on `/admin…`, show no Admin
//! button, and keep the public site, `/media/{file}` and the managed API (a token still writes).
//!
//! Run the headless half with:
//!     cargo test --no-default-features --features headless,corporate,blog,shop --test headless

use laravel::testing::prelude::*;

#[allow(dead_code)] // which helpers run depends on the compiled presets
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\nIDATx\x9cc\0\x01\0\0\x05\0\x01\r\n-\xb4\0\0\0\0IEND\xaeB`\x82";

#[allow(dead_code)]
fn managed(preset: &str, admin_enabled: bool) -> Application {
    let mut builder = app::testing::preset(preset);
    if !admin_enabled {
        builder = builder.with_env("ADMIN_ENABLED", "false");
    }
    builder
        .with_providers(|providers| {
            providers.add(managed::ManagedServiceProvider::for_tests(
                app::managed_site,
            ));
        })
        .create()
}

#[allow(dead_code)]
async fn token(scopes: &[&str]) -> String {
    let scopes: Vec<String> = scopes.iter().map(|s| (*s).to_owned()).collect();
    let (secret, _) = managed::issue("test", &scopes, 1)
        .await
        .expect("db")
        .expect("issued");
    secret
}

/// No panel, no button, the site and the API as before.
#[allow(dead_code)]
async fn assert_no_panel(app: &Application, preset: app::presets::Preset, kind: Option<&str>) {
    for path in ["/admin", "/admin/login", "/admin/r/settings"] {
        app.get(path).await.assert_not_found();
    }
    app.post("/admin/login")
        .form([("email", "a@example.com"), ("password", "x")])
        .await
        .assert_not_found();
    app::presets::seed(preset).await.expect("seed");
    let home = app.get("/").await;
    home.assert_ok();
    assert!(
        !home.text().contains(r#"href="/admin""#),
        "the public header links to the panel"
    );
    app.get("/healthz").await.assert_ok();
    app.get("/api/v1/manifest").await.assert_ok();

    // A token writes: an image (served by the always-on /media route) and, where the preset
    // has content entries, an entry.
    let secret = token(&["media:write", "entries:read", "entries:write"]).await;
    let up = app
        .post("/api/v1/media")
        .token(&secret)
        .json(serde_json::json!({"filename": "dot.png", "data": managed::encode_base64(PNG)}))
        .await;
    up.assert_status(201);
    let url = up.json()["url"].as_str().expect("url").to_owned();
    app.get(&url).await.assert_ok();
    if let Some(kind) = kind {
        app.post("/api/v1/entries")
            .token(&secret)
            .json(serde_json::json!({"kind": kind, "title": "Headless entry"}))
            .await
            .assert_status(201);
    }
}

macro_rules! no_panel_tests {
    ($($feature:literal => $preset:ident, $variant:ident, $kind:expr);* $(;)?) => {$(
        #[cfg(feature = $feature)]
        mod $preset {
            use super::*;

            /// A headless build: the panel is not compiled.
            #[cfg(feature = "headless")]
            fn headless() -> Application {
                managed($feature, true)
            }

            #[cfg(feature = "headless")]
            #[laravel::test(app = headless)]
            async fn a_headless_build_has_no_panel(app: Application) {
                assert_no_panel(&app, app::presets::Preset::$variant, $kind).await;
                // `db:seed` creates no first admin: there is no panel to sign in to.
                app::seeders::database().await.expect("seed");
                assert!(!app::data::has_rows("admin_users").await.expect("db"));
            }

            /// A full build with the panel switched off at run time.
            #[cfg(not(feature = "headless"))]
            fn disabled() -> Application {
                managed($feature, false)
            }

            #[cfg(not(feature = "headless"))]
            #[laravel::test(app = disabled)]
            async fn admin_enabled_false_hides_the_panel(app: Application) {
                assert_no_panel(&app, app::presets::Preset::$variant, $kind).await;
            }
        }
    )*};
}

no_panel_tests!(
    "corporate" => corporate, Corporate, Some("page");
    "blog" => blog, Blog, Some("post");
    "shop" => shop, Shop, None;
);
