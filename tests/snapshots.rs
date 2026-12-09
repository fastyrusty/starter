//! HTML snapshots of key pages (insta). A change to a template, the UI kit or seed data shows
//! up as a readable diff in `tests/snapshots/`, so a reviewer sees what a page really looks
//! like after an agent's change.
//!
//! Update after an intended change, then read the diff before committing:
//!     INSTA_UPDATE=always cargo test --test snapshots
//! (or `cargo insta review` if cargo-insta is installed). CI never writes snapshots.
//!
//! Full builds only: a `headless` page has no Admin button (`tests/headless.rs` checks that).
#![cfg(not(feature = "headless"))]

use laravel::testing::prelude::*;

use app::presets::{self, Preset};

/// Values that change on every run (CSRF tokens, ULIDs, asset hashes, dates) are replaced.
fn assert_page(name: &str, html: &str) {
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path("snapshots");
    settings.set_prepend_module_to_snapshot(false);
    for (pattern, replacement) in [
        (r#"(name="_token" value=")[^"]*"#, "$1[TOKEN]"),
        (r#"(name="csrf-token" content=")[^"]*"#, "$1[TOKEN]"),
        (r"\?id=[0-9A-Za-z]+", "?id=[HASH]"),
        (r"\b[0-9A-HJKMNP-TV-Z]{26}\b", "[ULID]"),
        (r"\d{4}-\d{2}-\d{2}(T[0-9:.]+Z?)?", "[DATE]"),
        (
            r"\b(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]* \d{1,2}, \d{4}\b",
            "[DATE]",
        ),
    ] {
        settings.add_filter(pattern, replacement);
    }
    settings.bind(|| insta::assert_snapshot!(name, html));
}

async fn snapshot(app: &Application, name: &str, path: &str) {
    let page = app.get(path).await;
    page.assert_ok();
    assert_page(name, &page.text());
}

async fn seed(preset: Preset) {
    admin::auth::upsert_local_user("admin@example.com", "Admin", "password", "admin")
        .await
        .unwrap();
    presets::seed(preset).await.unwrap();
}

fn first_preset() -> Application {
    app::testing::configure()
        .with_env("SITE_NAME", "Fasty Site")
        .create()
}

/// The login page is the same in every preset.
#[laravel::test(app = first_preset)]
async fn admin_login(app: Application) {
    snapshot(&app, "admin_login", "/admin/login").await;
}

#[cfg(feature = "corporate")]
mod corporate {
    use super::*;
    fn make() -> Application {
        app::testing::preset("corporate").create()
    }
    #[laravel::test(app = make)]
    async fn key_pages(app: Application) {
        seed(Preset::Corporate).await;
        snapshot(&app, "corporate_home", "/").await;
        snapshot(&app, "corporate_service", "/services/web-design").await;
        snapshot(&app, "corporate_contact", "/contact").await;
    }
}

#[cfg(feature = "blog")]
mod blog {
    use super::*;
    fn make() -> Application {
        app::testing::preset("blog").create()
    }
    #[laravel::test(app = make)]
    async fn key_pages(app: Application) {
        seed(Preset::Blog).await;
        snapshot(&app, "blog_home", "/").await;
        snapshot(&app, "blog_post", "/posts/one-binary").await;
    }
}

#[cfg(feature = "shop")]
mod shop {
    use super::*;
    fn make() -> Application {
        app::testing::preset("shop").create()
    }
    #[laravel::test(app = make)]
    async fn key_pages(app: Application) {
        seed(Preset::Shop).await;
        snapshot(&app, "shop_catalog", "/").await;
        snapshot(&app, "shop_product", "/products/sticker-pack").await;
        snapshot(&app, "shop_cart_empty", "/cart").await;
    }
}

#[cfg(feature = "crm")]
mod crm {
    use super::*;
    fn make() -> Application {
        app::testing::preset("crm").create()
    }
    #[laravel::test(app = make)]
    async fn key_pages(app: Application) {
        seed(Preset::Crm).await;
        snapshot(&app, "crm_home", "/").await;
    }
}

#[cfg(feature = "kanban")]
mod kanban {
    use super::*;
    fn make() -> Application {
        app::testing::preset("kanban").create()
    }
    #[laravel::test(app = make)]
    async fn key_pages(app: Application) {
        seed(Preset::Kanban).await;
        snapshot(&app, "kanban_home", "/").await;
    }
}
