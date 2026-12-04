//! Panel routes and handlers. Server-rendered with the `admin::` and `ui::` MiniJinja views.

use std::collections::HashMap;
use std::sync::Arc;

use laravel::container::Inject;
use laravel::db::{self, col};
use laravel::hash::Password;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use laravel::view::View;
use serde_json::{Map, Value, json};

use crate::auth::{self, AdminUser, PanelPolicy, RequireAdmin, ResourcePolicy};
use crate::content_types::{self, ContentType};
use crate::panel::{PanelState, Widget};
use crate::resource::Resource;
use crate::schema::{ActionKind, ColumnType, Field, FieldType};
use crate::store::{self, ListQuery, Source, display};
use crate::values::{self, Record};

/// Mount the panel under `base` (`/admin`): login, dashboard, resources, types, media, Markdown preview.
pub fn routes(route: &mut Router, base: &str) {
    let base = base.to_owned();
    route.get("/media/{file}", media_file);
    route.prefix(&base).group(|route| {
        route.get("/login", login_form);
        route
            .post("/login", login)
            .middleware(laravel::http::middleware::Throttle::per_minute(10).bucket("admin-login"));
    });
    route
        .prefix(&base)
        .middleware(RequireAdmin {
            login_path: format!("{base}/login"),
        })
        .group(|route| {
            route.post("/logout", logout);
            route.get("/", dashboard);
            route.get("/types", types_index);
            route.get("/types/create", types_create);
            route.post("/types", types_store);
            route.get("/types/{id}/edit", types_edit);
            route.post("/types/{id}", types_update);
            route.post("/types/{id}/delete", types_destroy);
            route.get("/media", media_index);
            route.post("/media", media_store);
            route.post("/markdown/preview", markdown_preview);
            route.get("/r/{slug}", index);
            route.get("/r/{slug}/create", create);
            route.post("/r/{slug}", store);
            route.post("/r/{slug}/bulk", bulk);
            route.get("/r/{slug}/{id}/edit", edit);
            route.post("/r/{slug}/{id}", update);
            route.post("/r/{slug}/{id}/delete", destroy);
            route.post("/r/{slug}/{id}/actions/{action}", row_action);
        });
}

// ---------------------------------------------------------------- shell

async fn shell(
    panel: &PanelState,
    user: &AdminUser,
    active: &str,
    title: &str,
) -> laravel::Result<Map<String, Value>> {
    let base = &panel.path;
    let mut groups: Vec<(String, Vec<Value>)> = Vec::new();
    let mut push = |group: &str, item: Value| match groups.iter_mut().find(|(g, _)| g == group) {
        Some((_, items)) => items.push(item),
        None => groups.push((group.to_owned(), vec![item])),
    };
    let mut resources: Vec<&Arc<Resource>> = panel.resources.iter().collect();
    resources.sort_by_key(|r| r.sort);
    for r in resources {
        push(
            r.group.as_deref().unwrap_or("Resources"),
            json!({"label": r.plural, "url": format!("{base}/r/{}", r.slug), "icon": r.icon, "active": active == r.slug}),
        );
    }
    if panel.content_types {
        for ct in ContentType::all().await? {
            push(
                "Content types",
                json!({"label": ct.name, "url": format!("{base}/r/{}", ct.slug), "icon": ct.icon, "active": active == ct.slug}),
            );
        }
    }
    let mut system = vec![
        json!({"label": "Media", "url": format!("{base}/media"), "icon": "image", "active": active == "media"}),
    ];
    if panel.content_types && user.can(PanelPolicy::manage_content_types, ()).await? {
        system.push(json!({"label": "Content types", "url": format!("{base}/types"), "icon": "database", "active": active == "types"}));
    }
    let nav: Vec<Value> = groups
        .into_iter()
        .map(|(label, items)| json!({"label": label, "items": items}))
        .collect();
    let mut data = Map::new();
    data.insert(
        "panel".into(),
        json!({"brand": panel.brand, "path": base, "links": panel.links}),
    );
    data.insert("nav".into(), Value::from(nav));
    data.insert("system_nav".into(), Value::from(system));
    data.insert(
        "dashboard_active".into(),
        Value::from(active == "dashboard"),
    );
    data.insert("me".into(), serde_json::to_value(user).unwrap_or_default());
    data.insert("title".into(), Value::from(title));
    Ok(data)
}

fn page(name: &str, mut shell: Map<String, Value>, extra: Value, session: &Session) -> View {
    if let Value::Object(extra) = extra {
        shell.extend(extra);
    }
    shell.insert(
        "status".into(),
        session
            .get::<String>("status")
            .map(Value::from)
            .unwrap_or(Value::Null),
    );
    view(name, Value::Object(shell))
}

async fn resolve(panel: &PanelState, slug: &str) -> laravel::Result<Arc<Resource>> {
    if let Some(resource) = panel.find(slug) {
        return Ok(resource);
    }
    if panel.content_types
        && let Some(ct) = ContentType::find_by_slug(slug).await?
    {
        return Ok(Arc::new(ct.resource()));
    }
    Err(laravel::abort_with(404, "No such resource."))
}

/// Decoded `?key=value` pairs of the request, in order.
pub fn query_pairs(request: &Request) -> Vec<(String, String)> {
    request
        .uri()
        .query()
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (urldecode(k), urldecode(v))
        })
        .collect()
}

/// Percent-decode a query component (`+` is a space).
pub fn urldecode(text: &str) -> String {
    let bytes = text.replace('+', " ").into_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------- auth

/// `POST /admin/login` form.
#[laravel::input]
#[validate(anyone)]
pub struct Login {
    /// Account email.
    #[validate(required, email, max_length(255))]
    pub email: String,
    /// Account password (never logged).
    #[validate(required)]
    pub password: Password,
    /// Local path to return to after signing in.
    pub next: Option<String>,
}

/// `GET /admin/login`.
pub async fn login_form(panel: Inject<PanelState>, request: Request) -> laravel::Result<View> {
    if auth::current(request.session()?).await?.is_some() {
        return Ok(view(
            "admin::login",
            json!({"panel": {"brand": panel.brand, "path": panel.path}, "next": "", "driver": "local"}),
        ));
    }
    let next = query_pairs(&request)
        .into_iter()
        .find(|(k, _)| k == "next")
        .map(|(_, v)| v)
        .unwrap_or_default();
    let app_config = laravel::config();
    let config = app_config.section::<auth::AdminConfig>();
    Ok(view(
        "admin::login",
        json!({"panel": {"brand": panel.brand, "path": panel.path}, "next": next, "driver": config.driver}),
    ))
}

/// `POST /admin/login`: check the password, regenerate the session, redirect.
pub async fn login(panel: Inject<PanelState>, request: Request) -> laravel::Result<Redirect> {
    let app_config = laravel::config();
    let config = app_config.section::<auth::AdminConfig>();
    if config.driver != "local" {
        return Err(laravel::abort_with(
            501,
            "This panel signs in through the identity provider (ADMIN_AUTH=oidc).",
        ));
    }
    let form: Login = request.validate().await?;
    if auth::default_password_refused(app_config.app.env.is_production(), form.password.as_str()) {
        let mut errors = InvalidInput::new();
        errors.add(
            "password",
            "The default password is disabled in production. Set a new one with `site admin:user`.",
        );
        return Err(errors.into());
    }
    let user = match AdminUser::find_by_email(&form.email).await? {
        Some((user, Some(hash))) => {
            let hash = laravel::hash::PasswordHash::from(hash);
            laravel::hash::check(&form.password, &hash)
                .await
                .then_some(user)
        }
        _ => {
            // Spend the same time on unknown emails.
            let _ = laravel::hash::make(&form.password).await;
            None
        }
    };
    let Some(user) = user else {
        let mut errors = InvalidInput::new();
        errors.add("email", "These credentials do not match our records.");
        return Err(errors.into());
    };
    let session = request.session()?;
    session.regenerate()?;
    session.put(auth::SESSION_KEY, &user.id);
    let target = auth::safe_next(form.next.as_deref(), &panel.path);
    Ok(Redirect::to(target))
}

/// `POST /admin/logout`.
pub async fn logout(panel: Inject<PanelState>, session: Session) -> laravel::Result<Redirect> {
    session.invalidate()?;
    Ok(Redirect::to(format!("{}/login", panel.path)))
}

// ---------------------------------------------------------------- markdown preview

/// Body of `POST {panel}/markdown/preview` (JSON or form), sent by the markdown editor.
#[laravel::input]
#[validate(anyone)]
pub struct MarkdownPreview {
    /// Markdown source from the editor.
    #[validate(max_length(200000))]
    pub markdown: Option<String>,
}

/// Render Markdown the way public pages do (`ui::markdown`: pulldown-cmark + ammonia) for the
/// editor's Preview tab. Signed-in panel users only (`RequireAdmin`); CSRF like every POST.
pub async fn markdown_preview(request: Request) -> laravel::Result<Json<Value>> {
    let input: MarkdownPreview = request.validate().await?;
    let html = ui::markdown(input.markdown.as_deref().unwrap_or(""));
    Ok(Json(json!({ "html": html })))
}

// ---------------------------------------------------------------- dashboard

/// `GET /admin`: widgets and resource counts.
pub async fn dashboard(panel: Inject<PanelState>, session: Session) -> laravel::Result<View> {
    let user = auth::require(&session).await?;
    let mut stats = Vec::new();
    for widget in &panel.widgets {
        match widget {
            Widget::Count { label, resource } => {
                if let Some(r) = panel.find(resource) {
                    stats.push(json!({"label": label, "value": r.source.count().await?.to_string(), "url": format!("{}/r/{}", panel.path, r.slug)}));
                }
            }
            Widget::Custom { label, value } => {
                stats.push(json!({"label": label, "value": value().await?, "url": null}))
            }
        }
    }
    let mut resources = Vec::new();
    for r in &panel.resources {
        resources.push(json!({"label": r.plural, "icon": r.icon, "count": r.source.count().await?, "url": format!("{}/r/{}", panel.path, r.slug)}));
    }
    let shell = shell(&panel, &user, "dashboard", "Dashboard").await?;
    Ok(page(
        "admin::dashboard",
        shell,
        json!({"stats": stats, "resources": resources}),
        &session,
    ))
}

// ---------------------------------------------------------------- resources

fn tone_for(column: &crate::schema::Column, value: &str) -> String {
    column
        .tones
        .iter()
        .find(|(v, _)| v == value)
        .map(|(_, t)| t.clone())
        .unwrap_or_default()
}

async fn cells(
    panel: &PanelState,
    resource: &Resource,
    rows: &[Record],
) -> laravel::Result<Vec<Value>> {
    let mut labels: HashMap<String, HashMap<String, String>> = HashMap::new();
    for column in &resource.table.columns {
        if let Some(relation) = &column.relation {
            labels.insert(column.name.clone(), store::relation_labels(relation).await?);
        }
    }
    let base = format!("{}/r/{}", panel.path, resource.slug);
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let id = row.get("id").map(display).unwrap_or_default();
        let mut cells = Vec::new();
        for column in &resource.table.columns {
            let raw = row.get(&column.name).cloned().unwrap_or(Value::Null);
            let text = display(&raw);
            let cell = match column.kind {
                ColumnType::Money => {
                    let currency = row.get("currency").and_then(Value::as_str).unwrap_or("USD");
                    json!({"kind": "text", "text": raw.as_i64().map(|c| ui::money(c, currency)).unwrap_or_default()})
                }
                ColumnType::Boolean => {
                    let on = raw.as_i64() == Some(1);
                    json!({"kind": "badge", "text": if on { "Yes" } else { "No" }, "tone": if on { "success" } else { "" }})
                }
                ColumnType::Badge => {
                    json!({"kind": "badge", "text": text, "tone": tone_for(column, &text)})
                }
                ColumnType::Date => {
                    json!({"kind": "text", "text": text.get(..10).unwrap_or(&text)})
                }
                ColumnType::Image => json!({"kind": "image", "url": text}),
                ColumnType::Relation => {
                    let label = labels
                        .get(&column.name)
                        .and_then(|m| m.get(&text))
                        .cloned()
                        .unwrap_or_default();
                    json!({"kind": "text", "text": label})
                }
                ColumnType::Text | ColumnType::Number => {
                    let short: String = text.chars().take(80).collect();
                    json!({"kind": "text", "text": short})
                }
            };
            cells.push(cell);
        }
        out.push(json!({
            "id": id,
            "cells": cells,
            "edit_url": format!("{base}/{id}/edit"),
            "public_url": resource.public_link(row),
        }));
    }
    Ok(out)
}

/// `GET /admin/r/{slug}`: list with search, filters, sort and paging.
pub async fn index(
    panel: Inject<PanelState>,
    Params(slug): Params<String>,
    request: Request,
) -> laravel::Result<View> {
    let session = request.session()?;
    let user = auth::require(session).await?;
    let resource = resolve(&panel, &slug).await?;
    user.authorize(ResourcePolicy::view_any, &*resource).await?;

    let pairs = query_pairs(&request);
    let get = |key: &str| pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let sortable: Vec<&str> = resource
        .table
        .columns
        .iter()
        .filter(|c| c.sortable)
        .map(|c| c.name.as_str())
        .chain(["created_at", "updated_at"])
        .collect();
    let sort = get("sort")
        .filter(|s| sortable.contains(&s.as_str()))
        .unwrap_or_else(|| resource.table.default_sort.0.clone());
    let desc = match get("dir").as_deref() {
        Some("asc") => false,
        Some("desc") => true,
        _ => resource.table.default_sort.1,
    };
    let filters: Vec<(String, String)> = resource
        .table
        .filters
        .iter()
        .filter_map(|f| {
            get(&format!("filter[{}]", f.name))
                .filter(|v| !v.is_empty())
                .map(|v| (f.name.clone(), v))
        })
        .collect();
    let q = get("q").unwrap_or_default();
    let query = ListQuery {
        search: Some(q.clone()),
        search_columns: resource
            .table
            .columns
            .iter()
            .filter(|c| c.searchable)
            .map(|c| c.name.clone())
            .collect(),
        filters: filters.clone(),
        sort: (sort.clone(), desc),
        page: get("page").and_then(|p| p.parse().ok()).unwrap_or(1),
        per_page: resource.table.per_page,
    };
    let result = resource.source.list(&query).await?;
    let rows = cells(&panel, &resource, &result.rows).await?;

    let mut keep = vec![
        format!("q={}", auth::urlencode(&q)),
        format!("sort={sort}"),
        format!("dir={}", if desc { "desc" } else { "asc" }),
    ];
    for (k, v) in &filters {
        keep.push(format!("filter%5B{k}%5D={}", auth::urlencode(v)));
    }
    let page_base = format!("?{}&", keep.join("&"));
    let columns: Vec<Value> = resource
        .table
        .columns
        .iter()
        .map(|c| {
            let next_dir = if c.name == sort && !desc {
                "desc"
            } else {
                "asc"
            };
            json!({
                "label": c.label, "sortable": c.sortable, "active": c.name == sort, "desc": desc,
                "url": format!("?q={}&sort={}&dir={next_dir}", auth::urlencode(&q), c.name),
            })
        })
        .collect();
    let filter_views: Vec<Value> = resource
        .table
        .filters
        .iter()
        .map(|f| {
            let current = filters.iter().find(|(k, _)| *k == f.name).map(|(_, v)| v.clone()).unwrap_or_default();
            json!({"name": format!("filter[{}]", f.name), "label": f.label, "options": f.options, "value": current})
        })
        .collect();
    let can_create = user.can(ResourcePolicy::create, &*resource).await?;
    let can_delete = user.can(ResourcePolicy::delete, &*resource).await?;
    let bulk: Vec<Value> = resource
        .table
        .bulk_actions
        .iter()
        .filter(|a| !a.destructive || can_delete)
        .filter(|_| can_create || can_delete)
        .map(|a| json!({"name": a.name, "label": a.label, "destructive": a.destructive}))
        .collect();

    let shell = shell(&panel, &user, &resource.slug, &resource.plural).await?;
    Ok(page(
        "admin::resources.index",
        shell,
        json!({
            "resource": {"slug": resource.slug, "label": resource.label, "plural": resource.plural, "url": format!("{}/r/{}", panel.path, resource.slug)},
            "columns": columns, "rows": rows, "filters": filter_views, "bulk": bulk, "q": q,
            "sort": sort, "dir": if desc { "desc" } else { "asc" },
            "page": result.page, "pages": result.pages, "total": result.total, "page_base": page_base,
            "can_create": can_create, "can_delete": can_delete,
            "row_actions": resource.table.row_actions.iter().map(|a| json!({"name": a.name, "label": a.label})).collect::<Vec<_>>(),
        }),
        session,
    ))
}

async fn form_fields(resource: &Resource, record: &Record) -> laravel::Result<Vec<Value>> {
    let mut out = Vec::new();
    for field in &resource.form.fields {
        let options = match (&field.kind, &field.relation) {
            (FieldType::Relation | FieldType::RelationMany, Some(rel)) => {
                store::relation_options(rel).await?
            }
            _ => field.options.clone(),
        };
        let value = values::form_value(field, record.get(&field.name));
        out.push(json!({
            "name": field.name, "label": field.label, "kind": field.kind.as_str(), "required": field.required,
            "help": field.help, "placeholder": field.placeholder, "options": options, "value": value,
            "wide": field.wide, "source": field.source,
        }));
    }
    Ok(out)
}

async fn render_form(
    panel: &PanelState,
    user: &AdminUser,
    resource: &Resource,
    record: Option<Record>,
    session: &Session,
) -> laravel::Result<View> {
    let editing = record.is_some();
    let record = record.unwrap_or_default();
    let fields = form_fields(resource, &record).await?;
    let id = record.get("id").map(display).unwrap_or_default();
    let base = format!("{}/r/{}", panel.path, resource.slug);
    let title = if editing {
        record
            .get(&resource.title_column)
            .map(display)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| format!("Edit {}", resource.label))
    } else {
        format!("New {}", resource.label.to_lowercase())
    };
    let media: Vec<String> = media_urls().await.unwrap_or_default();
    let shell = shell(panel, user, &resource.slug, &title).await?;
    Ok(page(
        "admin::resources.form",
        shell,
        json!({
            "resource": {"slug": resource.slug, "label": resource.label, "plural": resource.plural, "url": base},
            "fields": fields, "editing": editing, "id": id,
            "action": if editing { format!("{base}/{id}") } else { base.clone() },
            "delete_url": if editing { Some(format!("{base}/{id}/delete")) } else { None },
            "can_delete": editing && user.can(ResourcePolicy::delete, resource).await?,
            "public_url": if editing { resource.public_link(&record) } else { None },
            "media": media,
            "row_actions": if editing { resource.table.row_actions.iter().map(|a| json!({"label": a.label, "url": format!("{base}/{id}/actions/{}", a.name)})).collect::<Vec<_>>() } else { Vec::new() },
        }),
        session,
    ))
}

/// `GET /admin/r/{slug}/create`.
pub async fn create(
    panel: Inject<PanelState>,
    Params(slug): Params<String>,
    session: Session,
) -> laravel::Result<View> {
    let user = auth::require(&session).await?;
    let resource = resolve(&panel, &slug).await?;
    user.authorize(ResourcePolicy::create, &*resource).await?;
    render_form(&panel, &user, &resource, None, &session).await
}

/// `GET /admin/r/{slug}/{id}/edit`.
pub async fn edit(
    panel: Inject<PanelState>,
    Params((slug, id)): Params<(String, String)>,
    session: Session,
) -> laravel::Result<View> {
    let user = auth::require(&session).await?;
    let resource = resolve(&panel, &slug).await?;
    user.authorize(ResourcePolicy::update, &*resource).await?;
    let record = resource.source.find(&id).await?.or_abort(404)?;
    render_form(&panel, &user, &resource, Some(record), &session).await
}

/// Typed input (when the resource has one) → schema coercion → unique checks.
async fn validated(
    resource: &Resource,
    request: &Request,
    id: Option<&str>,
) -> laravel::Result<Record> {
    let (input, fields): (Record, Vec<Field>) = match &resource.input {
        Some(typed) => {
            let input = typed(request).await?;
            let fields = resource
                .form
                .fields
                .iter()
                .filter(|f| input.contains_key(&f.name))
                .cloned()
                .collect();
            (input, fields)
        }
        None => (
            request.parse::<Map<String, Value>>()?,
            resource.form.fields.clone(),
        ),
    };
    let record = values::coerce(&fields, &input).map_err(laravel::Error::from)?;
    let mut errors = InvalidInput::new();
    for field in fields.iter().filter(|f| f.unique) {
        if let Some(value) = record
            .get(&field.name)
            .filter(|v| !v.is_null() && v.as_str() != Some(""))
            && resource.source.taken(&field.name, value, id).await?
        {
            errors.add(
                field.name.clone(),
                format!("This {} is already taken.", field.label.to_lowercase()),
            );
        }
    }
    if !errors.is_empty() {
        return Err(errors.into());
    }
    Ok(record)
}

/// `POST /admin/r/{slug}`: validate and create.
pub async fn store(
    panel: Inject<PanelState>,
    Params(slug): Params<String>,
    request: Request,
) -> laravel::Result<Redirect> {
    let user = auth::require(request.session()?).await?;
    let resource = resolve(&panel, &slug).await?;
    user.authorize(ResourcePolicy::create, &*resource).await?;
    let record = validated(&resource, &request, None).await?;
    let id = resource.source.insert(&record, resource.timestamps).await?;
    Ok(
        Redirect::to(format!("{}/r/{}/{id}/edit", panel.path, resource.slug))
            .with("status", format!("{} created.", resource.label)),
    )
}

/// `POST /admin/r/{slug}/{id}`: validate and update.
pub async fn update(
    panel: Inject<PanelState>,
    Params((slug, id)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Redirect> {
    let user = auth::require(request.session()?).await?;
    let resource = resolve(&panel, &slug).await?;
    user.authorize(ResourcePolicy::update, &*resource).await?;
    resource.source.find(&id).await?.or_abort(404)?;
    let record = validated(&resource, &request, Some(&id)).await?;
    resource
        .source
        .update(&id, &record, resource.timestamps)
        .await?;
    Ok(
        Redirect::to(format!("{}/r/{}/{id}/edit", panel.path, resource.slug))
            .with("status", format!("{} saved.", resource.label)),
    )
}

/// `POST /admin/r/{slug}/{id}/delete` (admins only).
pub async fn destroy(
    panel: Inject<PanelState>,
    Params((slug, id)): Params<(String, String)>,
    session: Session,
) -> laravel::Result<Redirect> {
    let user = auth::require(&session).await?;
    let resource = resolve(&panel, &slug).await?;
    user.authorize(ResourcePolicy::delete, &*resource).await?;
    resource.source.delete(&[id]).await?;
    Ok(Redirect::to(format!("{}/r/{}", panel.path, resource.slug))
        .with("status", format!("{} deleted.", resource.label)))
}

async fn run_action(
    user: &AdminUser,
    resource: &Resource,
    name: &str,
    ids: &[String],
    bulk: bool,
) -> laravel::Result<String> {
    let actions = if bulk {
        &resource.table.bulk_actions
    } else {
        &resource.table.row_actions
    };
    let action = actions.iter().find(|a| a.name == name).or_abort(404)?;
    match &action.kind {
        ActionKind::Delete => {
            user.authorize(ResourcePolicy::delete, resource).await?;
            let n = resource.source.delete(ids).await?;
            Ok(format!("Deleted {n} record(s)."))
        }
        ActionKind::Set { column, value } => {
            user.authorize(ResourcePolicy::update, resource).await?;
            let n = resource
                .source
                .set_column(ids, column, value, resource.timestamps)
                .await?;
            Ok(format!("{}: {n} record(s) updated.", action.label))
        }
    }
}

/// `POST /admin/r/{slug}/bulk`: run a bulk action on selected ids.
pub async fn bulk(
    panel: Inject<PanelState>,
    Params(slug): Params<String>,
    request: Request,
) -> laravel::Result<Redirect> {
    let user = auth::require(request.session()?).await?;
    let resource = resolve(&panel, &slug).await?;
    let input = request.parse::<Map<String, Value>>()?;
    let ids = values::ids_of(input.get("ids").or_else(|| input.get("ids[]")));
    let action = input.get("action").map(display).unwrap_or_default();
    let back = format!("{}/r/{}", panel.path, resource.slug);
    if ids.is_empty() {
        return Ok(Redirect::to(back).with("status", "Select at least one record."));
    }
    let message = run_action(&user, &resource, &action, &ids, true).await?;
    Ok(Redirect::to(back).with("status", message))
}

/// `POST /admin/r/{slug}/{id}/actions/{action}`: run a row action.
pub async fn row_action(
    panel: Inject<PanelState>,
    Params((slug, id, action)): Params<(String, String, String)>,
    session: Session,
) -> laravel::Result<Redirect> {
    let user = auth::require(&session).await?;
    let resource = resolve(&panel, &slug).await?;
    let message = run_action(&user, &resource, &action, std::slice::from_ref(&id), false).await?;
    Ok(
        Redirect::to(format!("{}/r/{}/{id}/edit", panel.path, resource.slug))
            .with("status", message),
    )
}

// ---------------------------------------------------------------- content types

/// `/admin/types` form: a content type and its field rows.
#[laravel::input]
#[validate(anyone)]
pub struct ContentTypeInput {
    /// Display name.
    #[validate(required, max_length(120))]
    pub name: String,
    /// URL slug.
    #[validate(required, max_length(64), regex("^[a-z0-9]+(-[a-z0-9]+)*$"))]
    pub slug: String,
    /// Description.
    #[validate(max_length(500))]
    pub description: Option<String>,
    /// Icon name.
    #[validate(max_length(40))]
    pub icon: Option<String>,
    /// Field rows; empty rows are skipped.
    #[serde(default)]
    pub fields: Vec<FieldRow>,
}

/// One field row of the content type form.
#[laravel::input]
pub struct FieldRow {
    /// Field name.
    #[validate(max_length(63))]
    pub name: Option<String>,
    /// Label.
    #[validate(max_length(120))]
    pub label: Option<String>,
    /// Field type (snake_case).
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Required checkbox.
    #[serde(default)]
    pub required: bool,
    /// Select options: `value:Label, ...`.
    pub options: Option<String>,
    /// Relation: `table.column` or `type:slug.field`.
    pub relation: Option<String>,
    /// Help text.
    pub help: Option<String>,
}

fn field_rows(fields: &[Field]) -> Vec<Value> {
    fields
        .iter()
        .map(|f| {
            json!({"name": f.name, "label": f.label, "type": f.kind.as_str(), "required": f.required,
                   "options": content_types::options_text(&f.options), "relation": content_types::relation_text(&f.relation),
                   "help": f.help.clone().unwrap_or_default()})
        })
        .collect()
}

fn build_fields(rows: &[FieldRow]) -> Result<Vec<Field>, InvalidInput> {
    let mut errors = InvalidInput::new();
    let mut fields: Vec<Field> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let Some(name) = row.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else {
            continue;
        };
        if !crate::util::is_identifier(name)
            || ["id", "type_id", "created_at", "updated_at"].contains(&name)
        {
            errors.add(
                format!("fields.{index}.name"),
                "Use lowercase letters, digits and underscores (not id/created_at/updated_at).",
            );
            continue;
        }
        if fields.iter().any(|f| f.name == name) {
            errors.add(
                format!("fields.{index}.name"),
                "Each field needs a unique name.",
            );
            continue;
        }
        let Some(kind) = row.kind.as_deref().and_then(FieldType::parse) else {
            errors.add(format!("fields.{index}.type"), "Choose a field type.");
            continue;
        };
        let mut field = Field::new(name, kind);
        if let Some(label) = row.label.as_deref().filter(|l| !l.trim().is_empty()) {
            field.label = label.trim().to_owned();
        }
        field.required = row.required;
        field.help = row.help.clone().filter(|h| !h.trim().is_empty());
        if kind == FieldType::Select {
            field.options = content_types::parse_options(row.options.as_deref().unwrap_or(""));
            if field.options.is_empty() {
                errors.add(
                    format!("fields.{index}.options"),
                    "A select needs options, like draft:Draft, published:Published.",
                );
            }
        }
        if matches!(kind, FieldType::Relation | FieldType::RelationMany) {
            field.relation = row
                .relation
                .as_deref()
                .and_then(content_types::parse_relation);
            if field.relation.is_none() {
                errors.add(
                    format!("fields.{index}.relation"),
                    "A relation needs a target like companies.name or type:authors.title.",
                );
            }
        }
        if kind == FieldType::Slug {
            field.source = fields
                .iter()
                .find(|f| f.kind == FieldType::Text)
                .map(|f| f.name.clone());
            field.unique = true;
        }
        fields.push(field);
    }
    if fields.is_empty() {
        errors.add("fields", "Add at least one field.");
    }
    if errors.is_empty() {
        Ok(fields)
    } else {
        Err(errors)
    }
}

fn field_types() -> Vec<Value> {
    FieldType::ALL
        .iter()
        .map(|k| json!({"value": k.as_str(), "label": k.as_str().replace('_', " ")}))
        .collect()
}

/// `GET /admin/types` (admins only).
pub async fn types_index(panel: Inject<PanelState>, session: Session) -> laravel::Result<View> {
    let user = auth::require(&session).await?;
    user.authorize(PanelPolicy::manage_content_types, ())
        .await?;
    let mut types = Vec::new();
    for ct in ContentType::all().await? {
        let count = Source::Records {
            type_id: ct.id.clone(),
        }
        .count()
        .await?;
        types.push(json!({"id": ct.id, "name": ct.name, "slug": ct.slug, "description": ct.description, "icon": ct.icon, "fields": ct.fields.len(), "records": count}));
    }
    let shell = shell(&panel, &user, "types", "Content types").await?;
    Ok(page(
        "admin::types.index",
        shell,
        json!({"types": types}),
        &session,
    ))
}

async fn types_form(
    panel: &PanelState,
    user: &AdminUser,
    ct: Option<ContentType>,
    session: &Session,
) -> laravel::Result<View> {
    let title = ct
        .as_ref()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "New content type".into());
    let shell = shell(panel, user, "types", &title).await?;
    let (action, value) = match &ct {
        Some(ct) => (
            format!("{}/types/{}", panel.path, ct.id),
            json!({"id": ct.id, "name": ct.name, "slug": ct.slug, "description": ct.description, "icon": ct.icon, "fields": field_rows(&ct.fields)}),
        ),
        None => (
            format!("{}/types", panel.path),
            json!({"id": "", "name": "", "slug": "", "description": "", "icon": "database",
                   "fields": [{"name": "title", "label": "Title", "type": "text", "required": true, "options": "", "relation": "", "help": ""},
                              {"name": "slug", "label": "Slug", "type": "slug", "required": false, "options": "", "relation": "", "help": ""},
                              {"name": "body", "label": "Body", "type": "markdown", "required": false, "options": "", "relation": "", "help": ""}]}),
        ),
    };
    Ok(page(
        "admin::types.form",
        shell,
        json!({"type": value, "action": action, "editing": ct.is_some(), "field_types": field_types()}),
        session,
    ))
}

/// `GET /admin/types/create`.
pub async fn types_create(panel: Inject<PanelState>, session: Session) -> laravel::Result<View> {
    let user = auth::require(&session).await?;
    user.authorize(PanelPolicy::manage_content_types, ())
        .await?;
    types_form(&panel, &user, None, &session).await
}

/// `GET /admin/types/{id}/edit`.
pub async fn types_edit(
    panel: Inject<PanelState>,
    Params(id): Params<String>,
    session: Session,
) -> laravel::Result<View> {
    let user = auth::require(&session).await?;
    user.authorize(PanelPolicy::manage_content_types, ())
        .await?;
    let ct = ContentType::find(&id).await?.or_abort(404)?;
    types_form(&panel, &user, Some(ct), &session).await
}

async fn save_type(
    panel: &PanelState,
    request: &Request,
    id: Option<&str>,
) -> laravel::Result<String> {
    let user = auth::require(request.session()?).await?;
    user.authorize(PanelPolicy::manage_content_types, ())
        .await?;
    let input: ContentTypeInput = request.validate().await?;
    let fields = build_fields(&input.fields).map_err(laravel::Error::from)?;
    let mut errors = InvalidInput::new();
    if panel.find(&input.slug).is_some()
        || ["types", "media", "login", "logout"].contains(&input.slug.as_str())
    {
        errors.add("slug", "This slug is used by the panel.");
    }
    let mut taken = db::table("content_types").filter(col("slug").eq(input.slug.clone()));
    if let Some(id) = id {
        taken = taken.filter(col("id").ne(id.to_owned()));
    }
    if taken.exists().await? {
        errors.add("slug", "This slug is already taken.");
    }
    if !errors.is_empty() {
        return Err(errors.into());
    }
    let fields_json = serde_json::to_string(&fields).unwrap_or_else(|_| "[]".into());
    let now = crate::util::now();
    let values = db::Values::new()
        .set("name", input.name.clone())
        .set("slug", input.slug.clone())
        .set("description", input.description.clone().unwrap_or_default())
        .set(
            "icon",
            input.icon.clone().unwrap_or_else(|| "database".into()),
        )
        .set("fields_json", fields_json)
        .set("updated_at", now.clone());
    match id {
        Some(id) => {
            db::table("content_types")
                .filter(col("id").eq(id.to_owned()))
                .update(values)
                .await?;
            Ok(id.to_owned())
        }
        None => {
            let id = crate::util::new_id();
            db::table("content_types")
                .insert(values.set("id", id.clone()).set("created_at", now))
                .await?;
            Ok(id)
        }
    }
}

/// `POST /admin/types`.
pub async fn types_store(panel: Inject<PanelState>, request: Request) -> laravel::Result<Redirect> {
    let id = save_type(&panel, &request, None).await?;
    Ok(Redirect::to(format!("{}/types/{id}/edit", panel.path))
        .with("status", "Content type created."))
}

/// `POST /admin/types/{id}`.
pub async fn types_update(
    panel: Inject<PanelState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Redirect> {
    ContentType::find(&id).await?.or_abort(404)?;
    save_type(&panel, &request, Some(&id)).await?;
    Ok(Redirect::to(format!("{}/types/{id}/edit", panel.path))
        .with("status", "Content type saved."))
}

/// `POST /admin/types/{id}/delete`.
pub async fn types_destroy(
    panel: Inject<PanelState>,
    Params(id): Params<String>,
    session: Session,
) -> laravel::Result<Redirect> {
    let user = auth::require(&session).await?;
    user.authorize(PanelPolicy::manage_content_types, ())
        .await?;
    db::table("content_records")
        .filter(col("type_id").eq(id.clone()))
        .delete()
        .await?;
    db::table("content_types")
        .filter(col("id").eq(id))
        .delete()
        .await?;
    Ok(Redirect::to(format!("{}/types", panel.path))
        .with("status", "Content type and its records deleted."))
}

// ---------------------------------------------------------------- media

/// Where uploads live: `$APP_DATA_DIR/media` (default `storage/app/media`).
pub fn media_dir() -> std::path::PathBuf {
    let base = std::env::var("APP_DATA_DIR").unwrap_or_else(|_| "storage/app".into());
    std::path::Path::new(&base).join("media")
}

async fn media_urls() -> laravel::Result<Vec<String>> {
    let rows: Vec<String> = db::table("media")
        .order_by(col("created_at").desc())
        .limit(200)
        .pluck("path")
        .await?;
    Ok(rows)
}

/// `POST /admin/media` upload.
#[laravel::input]
#[validate(anyone)]
pub struct MediaUpload {
    /// The uploaded file: up to 10 MB, images, PDF, text, CSV or zip.
    #[validate(
        required,
        max_kilobytes(10240),
        extensions("png", "jpg", "jpeg", "gif", "webp", "pdf", "txt", "csv", "zip")
    )]
    pub file: UploadedFile,
    /// Alternative text for images.
    #[validate(max_length(255))]
    pub alt: Option<String>,
}

/// `GET /admin/media`: the media library.
pub async fn media_index(panel: Inject<PanelState>, session: Session) -> laravel::Result<View> {
    let user = auth::require(&session).await?;
    let rows: Vec<store::Row> = db::table("media")
        .order_by(col("created_at").desc())
        .limit(200)
        .get()
        .await?;
    let items: Vec<Value> = rows.into_iter().map(|r| Value::Object(r.0)).collect();
    let shell = shell(&panel, &user, "media", "Media").await?;
    Ok(page(
        "admin::media",
        shell,
        json!({"items": items}),
        &session,
    ))
}

/// `POST /admin/media`: store an upload under `media/`.
pub async fn media_store(panel: Inject<PanelState>, request: Request) -> laravel::Result<Redirect> {
    let user = auth::require(request.session()?).await?;
    user.authorize(PanelPolicy::upload_media, ()).await?;
    let upload: MediaUpload = request.validate().await?;
    let ext = upload
        .file
        .extension()
        .map(str::to_owned)
        .or_else(|| upload.file.client_extension().map(|e| e.to_lowercase()))
        .unwrap_or_else(|| "bin".into());
    let ext: String = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    let id = crate::util::new_id();
    let name = format!("{}.{ext}", id.to_lowercase());
    let dir = media_dir();
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| laravel::abort_with(500, e.to_string()))?;
    let bytes = upload.file.bytes().await?;
    tokio::fs::write(dir.join(&name), &bytes)
        .await
        .map_err(|e| laravel::abort_with(500, e.to_string()))?;
    db::table("media")
        .insert(
            db::Values::new()
                .set("id", id)
                .set("path", format!("/media/{name}"))
                .set("original_name", upload.file.client_name().to_owned())
                .set(
                    "mime",
                    upload
                        .file
                        .content_type()
                        .unwrap_or("application/octet-stream")
                        .to_owned(),
                )
                .set("size", bytes.len() as i64)
                .set("alt", upload.alt.clone().unwrap_or_default())
                .set("created_at", crate::util::now()),
        )
        .await?;
    Ok(Redirect::to(format!("{}/media", panel.path))
        .with("status", format!("Uploaded /media/{name}")))
}

/// `GET /media/{file}`: serve an uploaded file.
pub async fn media_file(Params(file): Params<String>) -> laravel::Result<laravel::http::File> {
    let ok = !file.is_empty()
        && file.len() < 64
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && !file.starts_with('.');
    if !ok {
        return Err(laravel::abort_with(404, "Not found."));
    }
    let path = media_dir().join(&file);
    let path = std::path::absolute(&path).unwrap_or(path);
    Ok(laravel::http::File::new(path))
}
