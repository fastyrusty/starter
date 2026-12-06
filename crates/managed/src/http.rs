//! The contract routes under `/api/v1`. Every route reads an optional Bearer token: without one
//! the public surface (published records, approved comments), with one what its scopes allow.
//! A malformed, unknown, revoked or expired token is a 401 (tokens in query strings are not read).

use laravel::container::Inject;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::adapter::{EntryFilter, PUBLIC, PUBLISHED, page_of};
use crate::tokens::{self, Token, can};
use crate::{ManagedState, PREFIX};

pub(crate) fn routes(route: &mut Router) {
    route.prefix(PREFIX).group(|route| {
        route.get("/manifest", manifest);
        route.get("/openapi.json", openapi);
        route.get("/entries", entries);
        route.get("/entries/{id}", entry);
        route.get("/terms", terms);
        route.get("/terms/{id}", term);
        route.get("/taxonomies", taxonomies);
        route.get("/comments", comments);
        route.get("/comments/{id}", comment);
        route.get("/menus", menus);
        route.get("/menus/{id}", menu);
        route.get("/settings", settings);
        route.get("/dictionary", dictionary);
        route.get("/tokens", list_tokens);
    });
}

#[derive(Serialize)]
struct Problem<'a> {
    error: &'a str,
    message: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    scope: &'a str,
}

fn problem(status: u16, error: &str, message: &str, scope: &str) -> Response {
    Json(Problem {
        error,
        message,
        scope,
    })
    .with_status(status)
}

fn unauthorized() -> Response {
    problem(
        401,
        "unauthorized",
        "a valid Bearer token is required (missing, unknown, revoked or expired)",
        "",
    )
    .with_header("www-authenticate", "Bearer realm=\"buildy\"")
}

fn not_found() -> Response {
    problem(404, "not_found", "not found", "")
}

fn ok<T: Serialize>(value: T) -> laravel::Result<Response> {
    Ok(Json(value).into_response())
}

/// The request's token: `Ok(None)` without an Authorization header (the public), `Err` with the
/// 401 for a malformed, unknown, revoked or expired one.
async fn token(request: &Request) -> laravel::Result<Result<Option<Token>, Response>> {
    let Some(header) = request
        .header("authorization")
        .map(str::trim)
        .filter(|h| !h.is_empty())
    else {
        return Ok(Ok(None));
    };
    let Some((scheme, secret)) = header.split_once(' ') else {
        return Ok(Err(unauthorized()));
    };
    if !scheme.eq_ignore_ascii_case("bearer") || secret.trim().is_empty() {
        return Ok(Err(unauthorized()));
    }
    Ok(match tokens::authenticate(secret).await? {
        Some(t) => Ok(Some(t)),
        None => Err(unauthorized()),
    })
}

macro_rules! reader {
    ($request:expr) => {
        match token(&$request).await? {
            Ok(t) => t,
            Err(response) => return Ok(response),
        }
    };
}

/// A list request: filters and paging.
#[derive(Default)]
struct Query {
    kind: String,
    status: String,
    locale: String,
    visibility: String,
    q: String,
    taxonomy: String,
    entry_id: String,
    page: usize,
    per_page: usize,
}

fn query_of(request: &Request) -> Query {
    let mut q = Query::default();
    for (k, v) in admin::http::query_pairs(request) {
        match k.as_str() {
            "kind" => q.kind = v.trim().to_owned(),
            "status" => q.status = v,
            "locale" => q.locale = v,
            "visibility" => q.visibility = v,
            "q" => q.q = v.trim().to_owned(),
            "taxonomy" => q.taxonomy = v.trim().to_owned(),
            "entry_id" => q.entry_id = v.trim().to_owned(),
            "page" => q.page = v.parse().unwrap_or(0),
            "per_page" => q.per_page = v.parse().unwrap_or(0),
            _ => {}
        }
    }
    q
}

impl ManagedState {
    fn other_locale(&self, l: &str) -> bool {
        !l.is_empty() && l != self.locale
    }
}

pub async fn manifest(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let _ = reader!(request);
    ok(state.manifest().await?)
}

pub async fn entries(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let tok = reader!(request);
    let q = query_of(&request);
    let f = EntryFilter {
        kind: q.kind.clone(),
        q: q.q.clone(),
        drafts: can(tok.as_ref(), "entries:read"),
        status: q.status.clone(),
        ..EntryFilter::default()
    };
    let hidden = state.other_locale(&q.locale)
        || (!q.visibility.is_empty() && q.visibility != PUBLIC)
        || (!f.drafts && !f.status.is_empty() && f.status != PUBLISHED);
    let all = if hidden {
        Vec::new()
    } else {
        state.entries_of(&f).await?
    };
    ok(page_of(q.page, q.per_page, &all))
}

pub async fn entry(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = reader!(request);
    let f = EntryFilter {
        id,
        drafts: can(tok.as_ref(), "entries:read"),
        ..EntryFilter::default()
    };
    match state.entries_of(&f).await?.into_iter().next() {
        Some(e) => ok(e),
        None => Ok(not_found()),
    }
}

pub async fn terms(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let _ = reader!(request);
    let q = query_of(&request);
    let all = if state.other_locale(&q.locale) {
        Vec::new()
    } else {
        state.terms_of(&q.taxonomy, "").await?
    };
    ok(page_of(q.page, q.per_page, &all))
}

pub async fn term(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let _ = reader!(request);
    match state.terms_of("", &id).await?.into_iter().next() {
        Some(t) => ok(t),
        None => Ok(not_found()),
    }
}

pub async fn taxonomies(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let _ = reader!(request);
    ok(json!({"data": state.taxonomies().await?}))
}

pub async fn comments(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let tok = reader!(request);
    let q = query_of(&request);
    let all = if state.other_locale(&q.locale) {
        Vec::new()
    } else {
        state
            .comments_of(
                can(tok.as_ref(), "comments:read"),
                &q.entry_id,
                "",
                &q.status,
            )
            .await?
    };
    ok(page_of(q.page, q.per_page, &all))
}

pub async fn comment(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = reader!(request);
    match state
        .comments_of(can(tok.as_ref(), "comments:read"), "", &id, "")
        .await?
        .into_iter()
        .next()
    {
        Some(c) => ok(c),
        None => Ok(not_found()),
    }
}

pub async fn menus(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let _ = reader!(request);
    ok(json!({"data": [state.primary_menu().await?]}))
}

pub async fn menu(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let _ = reader!(request);
    if id != "primary" {
        return Ok(not_found());
    }
    ok(state.primary_menu().await?)
}

pub async fn settings(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let _ = reader!(request);
    ok(state.settings().await?)
}

pub async fn dictionary(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let _ = reader!(request);
    let locale = query_of(&request).locale;
    if state.other_locale(&locale) {
        return Ok(not_found());
    }
    ok(json!({"locale": state.locale, "messages": {}}))
}

/// `GET /tokens` (scope `tokens:write`): every token, no secrets.
pub async fn list_tokens(request: Request) -> laravel::Result<Response> {
    let Some(tok) = reader!(request) else {
        return Ok(unauthorized());
    };
    if !tok.can("tokens:write") {
        return Ok(problem(
            403,
            "forbidden",
            "the token lacks the scope tokens:write",
            "tokens:write",
        ));
    }
    ok(json!({"data": tokens::list().await?}))
}

/// `GET /openapi.json`: the routes this add-on serves (OpenAPI 3.1).
pub async fn openapi(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let _ = reader!(request);
    let get = |summary: &str, scope: &str| {
        let mut op = json!({"summary": summary, "responses": {"200": {"description": "OK"}}});
        if !scope.is_empty() {
            op["security"] = json!([{"bearer": [scope]}]);
        }
        json!({"get": op})
    };
    let mut paths = serde_json::Map::new();
    for (path, summary, scope) in [
        ("/manifest", "The record types", ""),
        ("/entries", "Entries (drafts with entries:read)", ""),
        ("/entries/{id}", "One entry", ""),
        ("/terms", "Terms", ""),
        ("/terms/{id}", "One term", ""),
        ("/taxonomies", "Taxonomies with their terms", ""),
        (
            "/comments",
            "Comments (every status with comments:read)",
            "",
        ),
        ("/comments/{id}", "One comment", ""),
        ("/menus", "Menus", ""),
        ("/menus/{id}", "One menu", ""),
        ("/settings", "Site settings", ""),
        ("/dictionary", "UI strings", ""),
        ("/tokens", "API tokens (no secrets)", "tokens:write"),
    ] {
        paths.insert(path.to_owned(), get(summary, scope));
    }
    ok(json!({
        "openapi": "3.1.0",
        "info": {"title": format!("{} API", state.site.name), "version": crate::CODEX_VERSION},
        "servers": [{"url": PREFIX}],
        "components": {"securitySchemes": {"bearer": {"type": "http", "scheme": "bearer"}}},
        "paths": Value::Object(paths),
    }))
}
