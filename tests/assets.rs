//! Embedded UI assets are served at `/vendor/ui/…` (scripts) and `/vendor/ui8kit/…` (the UI8Kit
//! stylesheet), and templates link them with a root-relative
//! path (`ui_asset` / `asset_path`), not the absolute request-host URL from `vendor_asset()`.

use laravel::testing::prelude::*;

fn app() -> Application {
    app::testing::configure().create()
}

fn app_prefixed() -> Application {
    app::testing::configure()
        .with_env("ASSET_URL", "/p/abc")
        .create()
}

/// Every `href`/`src` on `<link>` and `<script>` must be root-relative (or prefixed), never a
/// full `http://` URL to the application host.
fn assert_no_absolute_asset_urls(html: &str) {
    let lower = html.to_ascii_lowercase();
    for tag in ["<link ", "<script "] {
        let mut rest = lower.as_str();
        while let Some(start) = rest.find(tag) {
            let chunk = &rest[start..];
            let end = chunk.find('>').unwrap_or(chunk.len());
            let tag_html = &chunk[..end];
            assert!(
                !tag_html.contains("http://") && !tag_html.contains("https://"),
                "asset tag must not use an absolute URL: {tag_html}"
            );
            rest = &chunk[tag.len()..];
        }
    }
}

#[laravel::test(app = app)]
async fn pages_link_root_relative_ui_assets(app: Application) {
    let page = app.get("/").await;
    page.assert_ok();
    let html = page.text();
    assert!(
        html.contains(r#"href="/vendor/ui8kit/ui8kit.css?id="#),
        "expected root-relative ui8kit.css with a cache-busting id, got: {html}"
    );
    assert!(
        html.contains(r#"src="/vendor/ui/ui.js?id="#),
        "expected root-relative ui.js with a cache-busting id, got: {html}"
    );
    assert!(
        html.contains(r#"src="/vendor/ui/theme.js?id="#),
        "expected the pre-paint theme script, got: {html}"
    );
    assert_no_absolute_asset_urls(&html);
}

#[laravel::test(app = app)]
async fn ui8kit_showcase_renders_registry_blocks(app: Application) {
    let html = app.get("/ui8kit").await.assert_ok().text();
    for want in [
        r#"data-ui8kit="theme-toggle""#,
        r#"aria-pressed="false""#,
        "Build the page, keep the content",
        "Plans for every team",
    ] {
        assert!(html.contains(want), "missing {want}");
    }
}

#[laravel::test(app = app)]
async fn ui_stylesheet_is_served(app: Application) {
    let page = app.get("/").await.assert_ok().text();
    let href = page
        .split(r#"href=""#)
        .nth(1)
        .and_then(|s| s.split('"').next())
        .expect("stylesheet href");
    assert!(
        href.starts_with("/vendor/ui8kit/ui8kit.css?id="),
        "unexpected stylesheet href: {href}"
    );
    app.get(href)
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/css");
}

#[laravel::test(app = app_prefixed)]
async fn asset_url_prefixes_stylesheet_and_script(app: Application) {
    let page = app.get("/").await;
    page.assert_ok();
    let html = page.text();
    assert!(
        html.contains(r#"href="/p/abc/vendor/ui8kit/ui8kit.css?id="#),
        "expected ASSET_URL prefix on ui8kit.css, got: {html}"
    );
    assert!(
        html.contains(r#"src="/p/abc/vendor/ui/ui.js?id="#),
        "expected ASSET_URL prefix on ui.js, got: {html}"
    );
    assert_no_absolute_asset_urls(&html);
    // The application still serves assets at the un-prefixed path; the proxy strips ASSET_URL.
    app.get("/vendor/ui8kit/ui8kit.css")
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/css");
}
