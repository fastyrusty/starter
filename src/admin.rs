//! Schema-driven Entity v3 Admin Panel (MiniJinja + UI8Kit).

use std::collections::HashMap;

use laravel::prelude::*;
use serde_json::{Map, Value, json};

use crate::auth::{self, User};
use crate::http_util::{form_map, query_map};

pub fn routes(route: &mut Router) {
    route.get("/admin/login", login_form);
    route.post("/admin/login", login_submit);
    route.post("/admin/logout", logout);

    route.get("/admin", dashboard);
    route.get("/admin/collections/{collection}", collection_index);
    route.get("/admin/collections/{collection}/new", collection_new);
    route.post("/admin/collections/{collection}", collection_create);
    route.get("/admin/collections/{collection}/{id}/edit", collection_edit);
    route.post("/admin/collections/{collection}/{id}", collection_update);
    route.post(
        "/admin/collections/{collection}/{id}/delete",
        collection_delete,
    );
}

async fn require_admin_session(session: &Session) -> laravel::Result<Option<User>> {
    auth::current_user(session).await
}

async fn login_form(session: Session) -> laravel::Result<Response> {
    if auth::current_user(&session).await?.is_some() {
        return Ok(Redirect::to("/admin").into_response());
    }
    Ok(view("site::admin/login", json!({ "error": Value::Null })).into_response())
}

async fn login_submit(session: Session, req: Request) -> laravel::Result<Response> {
    let form = form_map(&req);
    let email = form.get("email").map(String::as_str).unwrap_or("").trim();
    let password = form.get("password").map(String::as_str).unwrap_or("");
    match auth::verify_credentials(email, password).await? {
        Some(user) => {
            session.regenerate()?;
            session.put(auth::SESSION_KEY, user.id);
            Ok(Redirect::to("/admin").into_response())
        }
        None => Ok(view(
            "site::admin/login",
            json!({ "error": "Invalid email or password." }),
        )
        .into_response()),
    }
}

async fn logout(session: Session) -> laravel::Result<Response> {
    session.invalidate()?;
    Ok(Redirect::to("/admin/login").into_response())
}

async fn dashboard(session: Session) -> laravel::Result<Response> {
    let Some(user) = require_admin_session(&session).await? else {
        return Ok(Redirect::to("/admin/login").into_response());
    };
    let loaded = entity::embedded_model();
    let report = entity::bind(loaded).await?;
    let mut stats = Vec::new();
    for c in &loaded.model.collections {
        let count = entity::count(c).await.unwrap_or(0);
        stats.push(json!({
            "name": c.name,
            "title": c.display_title(),
            "table": c.table_name(),
            "fields": c.fields.len(),
            "singleton": c.singleton,
            "versioned": c.versioned,
            "count": count,
        }));
    }
    Ok(view(
        "site::admin/dashboard",
        json!({
            "user": user,
            "report": report,
            "collections": stats,
        }),
    )
    .into_response())
}

async fn collection_index(
    Params(name): Params<String>,
    session: Session,
    req: Request,
) -> laravel::Result<Response> {
    let Some(user) = require_admin_session(&session).await? else {
        return Ok(Redirect::to("/admin/login").into_response());
    };
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Err(laravel::abort(404));
    };
    let q = query_map(&req);
    let search = q.get("q").cloned();
    let list = entity::list(
        col,
        &entity::ListParams {
            limit: 100,
            search: search.clone(),
            ..Default::default()
        },
    )
    .await?;
    let summary_fields: Vec<Value> = col
        .fields
        .iter()
        .filter(|f| {
            f.field_type != "text" && f.field_type != "json" && f.field_type != "manyToMany"
        })
        .take(5)
        .map(|f| json!({ "name": f.wire_name(), "title": f.display_title() }))
        .collect();
    Ok(view(
        "site::admin/collection_index",
        json!({
            "user": user,
            "collection": col,
            "all_collections": loaded.model.collections,
            "summary_fields": summary_fields,
            "records": list.items,
            "total": list.total,
            "q": search.unwrap_or_default(),
        }),
    )
    .into_response())
}

async fn collection_new(
    Params(name): Params<String>,
    session: Session,
) -> laravel::Result<Response> {
    let Some(user) = require_admin_session(&session).await? else {
        return Ok(Redirect::to("/admin/login").into_response());
    };
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Err(laravel::abort(404));
    };
    Ok(view(
        "site::admin/collection_form",
        json!({
            "user": user,
            "collection": col,
            "all_collections": loaded.model.collections,
            "record": Value::Null,
            "action": format!("/admin/collections/{}", col.name),
            "error": Value::Null,
        }),
    )
    .into_response())
}

async fn collection_create(
    Params(name): Params<String>,
    session: Session,
    req: Request,
) -> laravel::Result<Response> {
    let Some(user) = require_admin_session(&session).await? else {
        return Ok(Redirect::to("/admin/login").into_response());
    };
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Err(laravel::abort(404));
    };
    let form = form_map(&req);
    let data = form_to_entity_map(col, &form);
    match entity::create(loaded, col, &data).await {
        Ok(_) => Ok(Redirect::to(format!("/admin/collections/{}", col.name)).into_response()),
        Err(e) => Ok(view(
            "site::admin/collection_form",
            json!({
                "user": user,
                "collection": col,
                "all_collections": loaded.model.collections,
                "record": Value::Object(data),
                "action": format!("/admin/collections/{}", col.name),
                "error": e,
            }),
        )
        .into_response()),
    }
}

async fn collection_edit(
    Params((name, id)): Params<(String, String)>,
    session: Session,
) -> laravel::Result<Response> {
    let Some(user) = require_admin_session(&session).await? else {
        return Ok(Redirect::to("/admin/login").into_response());
    };
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Err(laravel::abort(404));
    };
    let Some(rec) = entity::get(col, &id).await? else {
        return Err(laravel::abort(404));
    };
    Ok(view(
        "site::admin/collection_form",
        json!({
            "user": user,
            "collection": col,
            "all_collections": loaded.model.collections,
            "record": Value::Object(rec),
            "action": format!("/admin/collections/{}/{}", col.name, id),
            "error": Value::Null,
        }),
    )
    .into_response())
}

async fn collection_update(
    Params((name, id)): Params<(String, String)>,
    session: Session,
    req: Request,
) -> laravel::Result<Response> {
    let Some(user) = require_admin_session(&session).await? else {
        return Ok(Redirect::to("/admin/login").into_response());
    };
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Err(laravel::abort(404));
    };
    let form = form_map(&req);
    let expected_version = form.get("_version").and_then(|s| s.parse::<i64>().ok());
    let data = form_to_entity_map(col, &form);
    match entity::patch(loaded, col, &id, &data, expected_version).await {
        Ok(_) => Ok(Redirect::to(format!("/admin/collections/{}", col.name)).into_response()),
        Err(e) => Ok(view(
            "site::admin/collection_form",
            json!({
                "user": user,
                "collection": col,
                "all_collections": loaded.model.collections,
                "record": Value::Object(data),
                "action": format!("/admin/collections/{}/{}", col.name, id),
                "error": e,
            }),
        )
        .into_response()),
    }
}

async fn collection_delete(
    Params((name, id)): Params<(String, String)>,
    session: Session,
) -> laravel::Result<Response> {
    let Some(user) = require_admin_session(&session).await? else {
        return Ok(Redirect::to("/admin/login").into_response());
    };
    if !user.is_admin() {
        return Err(laravel::abort_with(403, "Only admins may delete records."));
    }
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Err(laravel::abort(404));
    };
    let _ = entity::delete(col, &id).await?;
    Ok(Redirect::to(format!("/admin/collections/{}", col.name)).into_response())
}

fn form_to_entity_map(
    col: &entity::Collection,
    form: &HashMap<String, String>,
) -> Map<String, Value> {
    let mut out = Map::new();
    for f in &col.fields {
        let wire = f.wire_name().to_owned();
        let raw = form.get(&wire).map(String::as_str).unwrap_or("").trim();
        match f.field_type.as_str() {
            "boolean" => {
                out.insert(
                    wire,
                    Value::Bool(raw == "on" || raw == "true" || raw == "1"),
                );
            }
            "integer" | "money" => {
                if raw.is_empty() && f.nullable {
                    out.insert(wire, Value::Null);
                } else if let Ok(n) = raw.parse::<i64>() {
                    out.insert(wire, Value::from(n));
                } else if !raw.is_empty() {
                    out.insert(wire, Value::String(raw.to_owned()));
                }
            }
            "json" => {
                if raw.is_empty() && f.nullable {
                    out.insert(wire, Value::Null);
                } else if !raw.is_empty()
                    && let Ok(parsed) = entity::parse_portable_json(raw)
                {
                    out.insert(wire, parsed);
                }
            }
            "manyToMany" => {
                let ids: Vec<Value> = raw
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| Value::String(s.to_owned()))
                    .collect();
                out.insert(wire, Value::Array(ids));
            }
            _ => {
                if raw.is_empty() && f.nullable {
                    out.insert(wire, Value::Null);
                } else {
                    out.insert(wire, Value::String(raw.to_owned()));
                }
            }
        }
    }
    out
}
