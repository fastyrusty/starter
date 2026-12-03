//! Feature tests: every preset's public pages render, the admin requires a login, a signed-in
//! admin can list and create records, and the public forms store what they should.

use laravel::testing::prelude::*;
use serde_json::json;

use app::presets::{self, Preset};

async fn seeded(preset: Preset) -> String {
    let id = admin::auth::upsert_local_user("admin@example.com", "Admin", "password", "admin")
        .await
        .expect("admin user");
    presets::seed(preset).await.expect("seed");
    id
}

#[allow(dead_code)] // not every preset uses it in a single-preset export
fn admin_session(id: &str) -> serde_json::Value {
    json!({ "admin.id": id })
}

#[cfg(feature = "corporate")]
fn corporate() -> Application {
    app::testing::preset("corporate").create()
}
#[cfg(feature = "blog")]
fn blog() -> Application {
    app::testing::preset("blog").create()
}
#[cfg(feature = "shop")]
fn shop() -> Application {
    app::testing::preset("shop").create()
}
#[cfg(feature = "crm")]
fn crm() -> Application {
    app::testing::preset("crm").create()
}
#[cfg(feature = "kanban")]
fn kanban() -> Application {
    app::testing::preset("kanban").create()
}

#[cfg(feature = "corporate")]
#[laravel::test(app = corporate)]
async fn corporate_pages_render(app: Application) {
    seeded(Preset::Corporate).await;
    app.get("/healthz").await.assert_ok();
    app.get("/").await.assert_ok().assert_see("Services");
    app.get("/services/web-design")
        .await
        .assert_ok()
        .assert_see("Web design");
    app.get("/cases").await.assert_ok().assert_see("Northwind");
    app.get("/team").await.assert_ok().assert_see("Alex Morgan");
    app.get("/p/about").await.assert_ok().assert_see("About us");
    app.get("/p/missing").await.assert_not_found();
}

#[cfg(feature = "corporate")]
#[laravel::test(app = corporate)]
async fn contact_form_validates_and_stores_a_lead(app: Application) {
    seeded(Preset::Corporate).await;
    app.post("/contact")
        .from("/contact")
        .form([("name", ""), ("email", "nope")])
        .await
        .assert_redirect_back_with_errors(&["name", "email", "message"]);
    app.post("/contact")
        .form([
            ("name", "Tess"),
            ("email", "tess@example.com"),
            ("message", "We need a new website soon."),
        ])
        .await
        .assert_redirect_to("/contact");
    let lead = app::data::find_by("leads", "email", "tess@example.com")
        .await
        .unwrap()
        .expect("lead stored");
    assert_eq!(app::data::text(&lead, "status"), "new");
}

#[cfg(feature = "corporate")]
#[laravel::test(app = corporate)]
async fn admin_requires_login_and_creates_records(app: Application) {
    let id = seeded(Preset::Corporate).await;
    app.get("/admin").await.assert_redirect();
    app.post("/admin/login")
        .form([("email", "admin@example.com"), ("password", "wrong")])
        .from("/admin/login")
        .await
        .assert_redirect_back_with_errors(&["email"]);
    app.get("/admin")
        .with_session(admin_session(&id))
        .await
        .assert_ok()
        .assert_see("Leads");
    app.get("/admin/r/services")
        .with_session(admin_session(&id))
        .await
        .assert_ok()
        .assert_see("Web design");
    app.post("/admin/r/services")
        .with_session(admin_session(&id))
        .form([
            ("title", "Care plan"),
            ("status", "published"),
            ("price_from_cents", "1,000.00"),
            ("position", "9"),
        ])
        .await
        .assert_redirect();
    let service = app::data::find_by("services", "slug", "care-plan")
        .await
        .unwrap()
        .expect("service created");
    assert_eq!(app::data::int(&service, "price_from_cents"), 100_000);
    app.get("/services/care-plan")
        .await
        .assert_ok()
        .assert_see("$1,000.00");
}

#[cfg(feature = "corporate")]
#[laravel::test(app = corporate)]
async fn admin_login_with_password_works(app: Application) {
    seeded(Preset::Corporate).await;
    app.post("/admin/login")
        .form([("email", "admin@example.com"), ("password", "password")])
        .await
        .assert_redirect_to("/admin");
}

#[cfg(feature = "blog")]
#[laravel::test(app = blog)]
async fn blog_lists_posts_and_moderates_comments(app: Application) {
    seeded(Preset::Blog).await;
    app.get("/")
        .await
        .assert_ok()
        .assert_see("One binary, zero drama");
    app.get("/posts/one-binary")
        .await
        .assert_ok()
        .assert_see("Great write-up")
        .assert_dont_see("Buy now");
    app.get("/tags/rust")
        .await
        .assert_ok()
        .assert_see("One binary");
    app.get("/categories/design")
        .await
        .assert_ok()
        .assert_see("8px spacing");
    app.post("/posts/one-binary/comments")
        .form([("author_name", "Kai"), ("body", "Helpful, thanks")])
        .await
        .assert_redirect();
    let comment = app::data::find_by("comments", "author_name", "Kai")
        .await
        .unwrap()
        .expect("comment stored");
    assert_eq!(app::data::text(&comment, "status"), "pending");
    app.get("/posts/one-binary")
        .await
        .assert_dont_see("Helpful, thanks");
}

#[cfg(feature = "shop")]
#[laravel::test(app = shop)]
async fn shop_cart_and_checkout_create_an_order(app: Application) {
    seeded(Preset::Shop).await;
    app.get("/").await.assert_ok().assert_see("Sticker pack");
    let product = app::data::find_by("products", "slug", "sticker-pack")
        .await
        .unwrap()
        .unwrap();
    let product_id = app::data::text(&product, "id").to_owned();
    let added = app
        .post("/cart/add")
        .form([("product_id", product_id.as_str()), ("quantity", "3")])
        .await;
    added.assert_redirect_to("/cart");
    app.get("/cart")
        .with_cookies_from(&added)
        .await
        .assert_ok()
        .assert_see("$18.00");
    let placed = app
        .post("/checkout")
        .with_cookies_from(&added)
        .form([
            ("customer_name", "Bo"),
            ("email", "bo@example.com"),
            ("address", "1 Main street"),
        ])
        .await;
    placed.assert_redirect();
    let order = app::data::find_by("orders", "email", "bo@example.com")
        .await
        .unwrap()
        .expect("order stored");
    assert_eq!(app::data::int(&order, "total_cents"), 1_800);
    let product = app::data::find_by("products", "id", &product_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(app::data::int(&product, "stock"), 97);
}

#[cfg(feature = "crm")]
#[laravel::test(app = crm)]
async fn crm_pipeline_moves_deals(app: Application) {
    let id = seeded(Preset::Crm).await;
    app.get("/").await.assert_ok();
    app.get("/app").await.assert_redirect();
    app.get("/app")
        .with_session(admin_session(&id))
        .await
        .assert_ok()
        .assert_see("Website redesign");
    let deal = app::data::find_by("deals", "title", "Mobile app")
        .await
        .unwrap()
        .unwrap();
    app.post("/app/deals/move")
        .with_session(admin_session(&id))
        .json(json!({"task": app::data::text(&deal, "id"), "column": "won", "position": 0}))
        .await
        .assert_ok();
    let deal = app::data::find_by("deals", "title", "Mobile app")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(app::data::text(&deal, "stage"), "won");
    assert_eq!(app::data::int(&deal, "position"), 0);
}

#[cfg(feature = "kanban")]
#[laravel::test(app = kanban)]
async fn kanban_board_adds_and_moves_tasks(app: Application) {
    let id = seeded(Preset::Kanban).await;
    app.get("/app/boards/product-launch")
        .with_session(admin_session(&id))
        .await
        .assert_ok()
        .assert_see("SQLite backups");
    let task = app::data::find_by("tasks", "title", "Pick a domain")
        .await
        .unwrap()
        .unwrap();
    let done = app::data::find_by("board_columns", "name", "Done")
        .await
        .unwrap()
        .unwrap();
    app.post("/app/tasks/move")
        .with_session(admin_session(&id))
        .json(json!({"task": app::data::text(&task, "id"), "column": app::data::text(&done, "id"), "position": 0}))
        .await
        .assert_ok();
    let task = app::data::find_by("tasks", "title", "Pick a domain")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        app::data::text(&task, "column_id"),
        app::data::text(&done, "id")
    );
}
