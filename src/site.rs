//! Shared public-site helpers: layout data for `site::` views and the generic content-type pages.

use admin::content_types::ContentType;
use admin::store::{ListQuery, Source};
use laravel::prelude::*;
use laravel::view::View;
use serde_json::{Value, json};

use crate::config::StarterConfig;
use crate::presets::Preset;

/// A link in the public header.
pub struct NavItem {
    pub label: &'static str,
    pub url: &'static str,
}

pub fn site_name(preset: Preset) -> String {
    let config = laravel::config();
    let starter = config.section::<StarterConfig>();
    if starter.site_name.is_empty() {
        preset.default_name().to_owned()
    } else {
        starter.site_name.clone()
    }
}

/// The panel link in the public header: empty (no button) in a `headless` build or with
/// `ADMIN_ENABLED=false`, where `/admin` answers 404.
fn admin_url() -> &'static str {
    if cfg!(feature = "headless")
        || !laravel::config()
            .section::<admin::auth::AdminConfig>()
            .enabled
    {
        ""
    } else {
        "/admin"
    }
}

/// Render a `site::` view with the layout data every page needs: `site`, `active`, `status`.
pub fn render(session: &Session, name: &str, active: &str, data: Value) -> View {
    let preset = Preset::current();
    let nav: Vec<Value> = preset
        .nav()
        .iter()
        .map(|item| {
            let is_active = if item.url == "/" {
                active == "/"
            } else {
                active.starts_with(item.url)
            };
            json!({"label": item.label, "url": item.url, "active": is_active})
        })
        .collect();
    let cart_count = session
        .get::<Vec<crate::presets::CartLine>>("cart")
        .map(|c| c.iter().map(|l| l.quantity).sum::<i64>())
        .unwrap_or(0);
    let mut map = json!({
        "site": {
            "name": site_name(preset),
            "preset": preset.as_str(),
            "tagline": preset.tagline(),
            "nav": nav,
            "admin_url": admin_url(),
            "year": laravel::now().strftime("%Y").to_string(),
            "cart_count": cart_count,
            "shop": preset == Preset::Shop,
        },
        "active": active,
        "status": session.get::<String>("status"),
    });
    if let (Value::Object(target), Value::Object(extra)) = (&mut map, data) {
        target.extend(extra);
    }
    view(name, map)
}

pub fn routes(route: &mut Router) {
    route.get("/c/{type}", content_index);
    route.get("/c/{type}/{id}", content_show);
}

/// Published records of a runtime content type: `/c/{type}`.
pub async fn content_index(
    Params(slug): Params<String>,
    session: Session,
) -> laravel::Result<View> {
    let ct = ContentType::find_by_slug(&slug)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let source = Source::Records {
        type_id: ct.id.clone(),
    };
    let query = ListQuery {
        filters: vec![("status".into(), "published".into())],
        sort: ("created_at".into(), true),
        page: 1,
        per_page: 50,
        ..ListQuery::default()
    };
    let page = source.list(&query).await?;
    Ok(render(
        &session,
        "site::content.index",
        &format!("/c/{slug}"),
        json!({"type": ct, "records": page.rows}),
    ))
}

/// One published record: `/c/{type}/{id}` (the id or the record's slug).
pub async fn content_show(
    Params((slug, id)): Params<(String, String)>,
    session: Session,
) -> laravel::Result<View> {
    let ct = ContentType::find_by_slug(&slug)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let source = Source::Records {
        type_id: ct.id.clone(),
    };
    let record = match source.find(&id).await? {
        Some(record) => Some(record),
        None => source
            .all()
            .await?
            .into_iter()
            .find(|r| r.get("slug").and_then(Value::as_str) == Some(id.as_str())),
    };
    let record = record
        .filter(|r| {
            r.get("status")
                .and_then(Value::as_str)
                .is_none_or(|s| s == "published")
        })
        .ok_or_else(|| laravel::abort_with(404, "Not found."))?;
    let fields: Vec<Value> = ct
        .fields
        .iter()
        .filter(|f| !matches!(f.name.as_str(), "title" | "name" | "slug" | "status"))
        .map(|f| json!({"name": f.name, "label": f.label, "kind": f.kind, "value": record.get(&f.name)}))
        .collect();
    Ok(render(
        &session,
        "site::content.show",
        &format!("/c/{slug}"),
        json!({"type": ct, "record": record, "fields": fields}),
    ))
}
