//! Public SSR site reading directly from Entity v3 SQL tables.

use laravel::prelude::*;
use serde_json::{Map, Value, json};

use crate::http_util::form_map;

pub fn routes(route: &mut Router) {
    route.get("/", home);
    route.get("/blog", blog_index);
    route.get("/blog/{slug}", blog_show);
    route.get("/pages/{slug}", page_show);
    route.get("/shop", shop_index);
    route.get("/shop/{slug}", shop_show);
    route.get("/contact", contact_form);
    route.post("/contact", contact_submit);
}

async fn load_site_settings() -> laravel::Result<Value> {
    let loaded = entity::embedded_model();
    if let Some(col) = loaded.collection("siteSettings")
        && let Some(rec) = entity::get_singleton(col).await?
    {
        return Ok(Value::Object(rec));
    }
    Ok(json!({
        "siteName": "Fasty Starter",
        "tagline": "Entity v3 portable CMS",
        "currency": "USD",
        "shopEnabled": true
    }))
}

async fn home() -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let settings = load_site_settings().await?;
    let posts = match loaded.collection("posts") {
        Some(col) => {
            entity::list(
                col,
                &entity::ListParams {
                    limit: 6,
                    status: Some("published".into()),
                    ..Default::default()
                },
            )
            .await?
            .items
        }
        None => Vec::new(),
    };
    let products = match loaded.collection("products") {
        Some(col) => {
            entity::list(
                col,
                &entity::ListParams {
                    limit: 6,
                    status: Some("active".into()),
                    ..Default::default()
                },
            )
            .await?
            .items
        }
        None => Vec::new(),
    };
    let pages = match loaded.collection("pages") {
        Some(col) => {
            entity::list(
                col,
                &entity::ListParams {
                    limit: 10,
                    status: Some("published".into()),
                    ..Default::default()
                },
            )
            .await?
            .items
        }
        None => Vec::new(),
    };
    Ok(view(
        "site::home",
        json!({
            "settings": settings,
            "fingerprint": loaded.fingerprint,
            "posts": posts,
            "products": products,
            "pages": pages,
        }),
    )
    .into_response())
}

async fn blog_index() -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let settings = load_site_settings().await?;
    let posts = match loaded.collection("posts") {
        Some(col) => {
            entity::list(
                col,
                &entity::ListParams {
                    limit: 50,
                    status: Some("published".into()),
                    ..Default::default()
                },
            )
            .await?
            .items
        }
        None => Vec::new(),
    };
    Ok(view(
        "site::blog_index",
        json!({ "settings": settings, "posts": posts }),
    )
    .into_response())
}

async fn blog_show(Params(slug): Params<String>) -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let settings = load_site_settings().await?;
    let Some(col) = loaded.collection("posts") else {
        return Err(laravel::abort(404));
    };
    let Some(post) = entity::find_by(col, "slug", &slug).await? else {
        return Err(laravel::abort(404));
    };
    if post.get("status").and_then(Value::as_str) != Some("published") {
        return Err(laravel::abort(404));
    }
    Ok(view(
        "site::blog_show",
        json!({ "settings": settings, "post": post }),
    )
    .into_response())
}

async fn page_show(Params(slug): Params<String>) -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let settings = load_site_settings().await?;
    let Some(col) = loaded.collection("pages") else {
        return Err(laravel::abort(404));
    };
    let Some(page) = entity::find_by(col, "slug", &slug).await? else {
        return Err(laravel::abort(404));
    };
    if page.get("status").and_then(Value::as_str) != Some("published") {
        return Err(laravel::abort(404));
    }
    Ok(view(
        "site::page_show",
        json!({ "settings": settings, "page": page }),
    )
    .into_response())
}

async fn shop_index() -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let settings = load_site_settings().await?;
    let products = match loaded.collection("products") {
        Some(col) => {
            entity::list(
                col,
                &entity::ListParams {
                    limit: 50,
                    status: Some("active".into()),
                    ..Default::default()
                },
            )
            .await?
            .items
        }
        None => Vec::new(),
    };
    Ok(view(
        "site::shop_index",
        json!({ "settings": settings, "products": products }),
    )
    .into_response())
}

async fn shop_show(Params(slug): Params<String>) -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let settings = load_site_settings().await?;
    let Some(col) = loaded.collection("products") else {
        return Err(laravel::abort(404));
    };
    let Some(product) = entity::find_by(col, "slug", &slug).await? else {
        return Err(laravel::abort(404));
    };
    if product.get("status").and_then(Value::as_str) != Some("active") {
        return Err(laravel::abort(404));
    }
    Ok(view(
        "site::shop_show",
        json!({ "settings": settings, "product": product }),
    )
    .into_response())
}

async fn contact_form() -> laravel::Result<Response> {
    let settings = load_site_settings().await?;
    Ok(view(
        "site::contact",
        json!({ "settings": settings, "sent": false, "error": Value::Null }),
    )
    .into_response())
}

async fn contact_submit(req: Request) -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let settings = load_site_settings().await?;
    let form = form_map(&req);
    let mut data = Map::new();
    data.insert(
        "name".into(),
        Value::String(form.get("name").cloned().unwrap_or_default()),
    );
    data.insert(
        "email".into(),
        Value::String(form.get("email").cloned().unwrap_or_default()),
    );
    data.insert(
        "message".into(),
        Value::String(form.get("message").cloned().unwrap_or_default()),
    );
    data.insert("source".into(), Value::String("contact-form".into()));
    data.insert("status".into(), Value::String("new".into()));

    let Some(col) = loaded.collection("leads") else {
        return Err(laravel::abort(500));
    };
    match entity::create(loaded, col, &data).await {
        Ok(_) => Ok(view(
            "site::contact",
            json!({ "settings": settings, "sent": true, "error": Value::Null }),
        )
        .into_response()),
        Err(e) => Ok(view(
            "site::contact",
            json!({ "settings": settings, "sent": false, "error": e }),
        )
        .into_response()),
    }
}
