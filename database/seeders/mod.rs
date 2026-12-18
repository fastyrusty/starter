//! Idempotent seeder for the Entity v3 starter CMS model and default admin user.

use serde_json::{Map, Value, json};

pub async fn seed_all() -> laravel::Result<()> {
    let loaded = entity::embedded_model();

    let admin_email = std::env::var("ADMIN_EMAIL").unwrap_or_else(|_| "admin@example.com".into());
    let admin_password = std::env::var("ADMIN_PASSWORD").unwrap_or_else(|_| "password".into());
    if crate::auth::User::find_by_email(&admin_email).await?.is_none() {
        crate::auth::upsert_local_user(&admin_email, "Admin", &admin_password, "admin").await?;
    }

    if let Some(col) = loaded.collection("siteSettings")
        && entity::count(col).await? == 0
    {
        let _ = entity::create(
            loaded,
            col,
            &obj(json!({
                "siteName": "Fasty Starter",
                "tagline": "Entity v3 portable CMS — Rust & Go over one SQL database.",
                "homeUrl": "https://example.com",
                "defaultLocale": "en",
                "contactEmail": "hello@example.com",
                "currency": "USD",
                "shopEnabled": true
            })),
        )
        .await
        .map_err(laravel::Error::msg)?;
    }

    let mut cat_id = String::new();
    if let Some(col) = loaded.collection("categories") {
        if entity::count(col).await? == 0 {
            let rec = entity::create(
                loaded,
                col,
                &obj(json!({
                    "name": "Engineering",
                    "slug": "engineering",
                    "position": 1
                })),
            )
            .await
            .map_err(laravel::Error::msg)?;
            cat_id = rec
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
        } else if let Some(rec) = entity::find_by(col, "slug", "engineering").await? {
            cat_id = rec
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
        }
    }

    let mut tag_id = String::new();
    if let Some(col) = loaded.collection("tags") {
        if entity::count(col).await? == 0 {
            let rec = entity::create(
                loaded,
                col,
                &obj(json!({
                    "name": "Entity v3",
                    "slug": "entity-v3"
                })),
            )
            .await
            .map_err(laravel::Error::msg)?;
            tag_id = rec
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
        } else if let Some(rec) = entity::find_by(col, "slug", "entity-v3").await? {
            tag_id = rec
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
        }
    }

    if let Some(col) = loaded.collection("pages")
        && entity::count(col).await? == 0
    {
        let _ = entity::create(
            loaded,
            col,
            &obj(json!({
                "title": "About",
                "slug": "about",
                "bodyMd": "# About\n\nBuilt on **smarty-cab/entity v3** — real SQL tables, canonical fingerprint v3, and 1:1 Rust/Go parity.",
                "status": "published",
                "publishedAt": entity::now_utc(),
                "seo": { "title": "About", "description": "Entity v3 starter CMS" }
            })),
        )
        .await
        .map_err(laravel::Error::msg)?;
    }

    if let Some(col) = loaded.collection("posts")
        && entity::count(col).await? == 0
    {
        let tags_arr = if tag_id.is_empty() {
            json!([])
        } else {
            json!([tag_id])
        };
        let cat_val = if cat_id.is_empty() {
            Value::Null
        } else {
            Value::String(cat_id)
        };
        let _ = entity::create(
            loaded,
            col,
            &obj(json!({
                "title": "Welcome to Entity v3 Starter",
                "slug": "welcome-to-entity-v3",
                "excerpt": "One portable SQL model shared natively between Rust and Go with zero migrations.",
                "bodyMd": "## Single Source of Truth\n\nEvery collection in starter-cms.entity.json is a real SQL table with portable CHECK constraints and canonical fingerprint v3.",
                "categoryId": cat_val,
                "tags": tags_arr,
                "status": "published",
                "featured": true,
                "publishedAt": entity::now_utc()
            })),
        )
        .await
        .map_err(laravel::Error::msg)?;
    }

    let mut pcat_id = String::new();
    if let Some(col) = loaded.collection("productCategories")
        && entity::count(col).await? == 0
    {
            let rec = entity::create(
                loaded,
                col,
                &obj(json!({
                    "name": "Templates",
                    "slug": "templates",
                    "position": 1
                })),
            )
            .await
            .map_err(laravel::Error::msg)?;
            pcat_id = rec
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
    }
    if let Some(col) = loaded.collection("products")
        && entity::count(col).await? == 0
    {
        let cat_val = if pcat_id.is_empty() {
            Value::Null
        } else {
            Value::String(pcat_id)
        };
        let _ = entity::create(
            loaded,
            col,
            &obj(json!({
                "sku": "ENT-V3-001",
                "name": "Entity v3 Starter Kit",
                "slug": "entity-v3-starter-kit",
                "descriptionMd": "Portable CMS + Shop starter powered by urn:smarty-cab:entity:3.",
                "categoryId": cat_val,
                "currency": "USD",
                "priceMinor": 4900,
                "stock": 100,
                "weightKg": "0.250",
                "status": "active"
            })),
        )
        .await
        .map_err(laravel::Error::msg)?;
    }

    Ok(())
}

fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}
