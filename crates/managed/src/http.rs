//! The contract routes under `/api/v1`. Every route reads an optional Bearer token: without one
//! the public surface (published records, approved comments), with one what its scopes allow.
//! A malformed, unknown, revoked or expired token is a 401 (tokens in query strings are not read).

use laravel::container::Inject;
use laravel::http::middleware::LimitBody;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::reads::Query;
use crate::tokens::{self, Token};
use crate::writes::{Actor, Problem as WriteProblem, Refused};
use crate::{ManagedState, PREFIX};

pub(crate) fn routes(route: &mut Router) {
    route
        .post(crate::MCP_PATH, mcp)
        .middleware(LimitBody::bytes(
            buildy_mcp::contract().server.max_body_bytes,
        ));
    route.get(crate::MCP_PATH, mcp_not_allowed);
    route.delete(crate::MCP_PATH, mcp_not_allowed);
    route.prefix(PREFIX).group(|route| {
        route.get("/manifest", manifest);
        route.get("/openapi.json", openapi);
        route.get("/mcp-tools.json", mcp_tools);
        route.get("/entries", entries);
        route.post("/entries", store_entry);
        route.get("/entries/{id}", entry);
        route.put("/entries/{id}", put_entry);
        route.patch("/entries/{id}", put_entry);
        route.delete("/entries/{id}", destroy_entry);
        route.get("/terms", terms);
        route.post("/terms", store_term);
        route.get("/terms/{id}", term);
        route.put("/terms/{id}", put_term);
        route.delete("/terms/{id}", destroy_term);
        route.get("/taxonomies", taxonomies);
        route.get("/comments", comments);
        route.get("/comments/{id}", comment);
        route.post("/comments", store_comment);
        route.put("/comments/{id}", put_comment);
        route.delete("/comments/{id}", destroy_comment);
        route.get("/menus", menus);
        route.get("/menus/{id}", menu);
        route.put("/menus/{id}", put_menu);
        route.get("/settings", settings);
        route.put("/settings", put_settings);
        route.get("/settings/{key}", setting);
        route.put("/settings/{key}", put_setting);
        route.get("/content-types", content_types);
        route.post("/content-types", store_content_type);
        route.get("/content-types/{id}", content_type);
        route.put("/content-types/{id}", put_content_type);
        route.delete("/content-types/{id}", destroy_content_type);
        route.get("/graph", graph);
        route.get("/media", media_list);
        route
            .post("/media", media_store)
            .middleware(LimitBody::megabytes(8));
        route.delete("/media/{id}", media_destroy);
        route.get("/revisions", revisions);
        route.get("/revisions/{id}", revision);
        route.post("/revisions/{id}/restore", restore_revision);
        route.get("/dictionary", dictionary);
        route.get("/tokens", list_tokens);
        route.post("/tokens", store_token);
        route.delete("/tokens/{id}", destroy_token);
        route.get("/users", users);
        route.get("/users/{id}", user);
        route.get("/roles", roles);
        #[cfg(feature = "commerce")]
        {
            route.get("/orders", orders);
            route.get("/orders/{id}", order);
        }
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

pub(crate) fn query_of(request: &Request) -> Query {
    let mut q = Query::default();
    for (k, v) in admin::support::query_pairs(request) {
        match k.as_str() {
            "kind" => q.kind = v.trim().to_owned(),
            "status" => q.status = v,
            "locale" => q.locale = v,
            "visibility" => q.visibility = v,
            "q" => q.q = v.trim().to_owned(),
            "taxonomy" => q.taxonomy = v.trim().to_owned(),
            "entry_id" => q.entry_id = v.trim().to_owned(),
            "role" => q.role = v.trim().to_owned(),
            "customer_email" => q.customer_email = v.trim().to_owned(),
            "page" => q.page = v.parse().unwrap_or(0),
            "per_page" => q.per_page = v.parse().unwrap_or(0),
            _ => {}
        }
    }
    q
}

pub async fn manifest(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let _ = reader!(request);
    ok(state.manifest().await?)
}

pub async fn entries(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let tok = reader!(request);
    let q = query_of(&request);
    ok(state.list_entries(tok.as_ref(), &q).await?)
}

pub async fn entry(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = reader!(request);
    match state.get_entry(tok.as_ref(), &id).await? {
        Some(e) => ok(e),
        None => Ok(not_found()),
    }
}

pub async fn terms(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let _ = reader!(request);
    ok(state.list_terms(&query_of(&request)).await?)
}

pub async fn term(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let _ = reader!(request);
    match state.get_term(&id).await? {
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
    ok(state
        .list_comments(tok.as_ref(), &query_of(&request))
        .await?)
}

pub async fn comment(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = reader!(request);
    match state.get_comment(tok.as_ref(), &id).await? {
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
    match state.dictionary(&query_of(&request).locale) {
        Some(d) => ok(d),
        None => Ok(not_found()),
    }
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

/// The 403 of a token without `tokens:write`.
fn no_tokens_scope() -> Response {
    problem(
        403,
        "forbidden",
        "the token lacks the scope tokens:write",
        "tokens:write",
    )
}

/// `POST /tokens` (`{name, scopes, days}`): issues a token; the secret is in this answer only.
pub async fn store_token(request: Request) -> laravel::Result<Response> {
    let Some(tok) = reader!(request) else {
        return Ok(unauthorized());
    };
    if !tok.can("tokens:write") {
        return Ok(no_tokens_scope());
    }
    let invalid = |msg: &str| problem(422, "invalid", msg, "");
    let Ok(Value::Object(m)) = request.json::<Value>() else {
        return Ok(invalid("the body must be JSON: {name, scopes, days}"));
    };
    let name = m.get("name").and_then(Value::as_str).unwrap_or("");
    let scopes: Vec<String> = match m.get("scopes") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    let days = m.get("days").and_then(Value::as_i64).unwrap_or(0);
    match tokens::issue(name, &scopes, days).await? {
        Err(msg) => Ok(invalid(&msg)),
        Ok((secret, record)) => Ok(Json(json!({"token": secret, "record": record}))
            .with_status(201)
            .with_header("cache-control", "no-store")),
    }
}

/// `DELETE /tokens/{id}`: revokes a token at once (404 when there is no such active token).
pub async fn destroy_token(
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let Some(tok) = reader!(request) else {
        return Ok(unauthorized());
    };
    if !tok.can("tokens:write") {
        return Ok(no_tokens_scope());
    }
    if tokens::revoke(&id).await? {
        Ok(().into_response().with_status(204))
    } else {
        Ok(not_found())
    }
}

/// `GET /openapi.json`: the contract's OpenAPI 3.1 document of these routes (ui8kit/contract
/// `openapi.json`, vendored in `crates/managed/contract`), with `servers` = `/api/v1` and without
/// the order routes, which only a commerce site serves.
pub async fn openapi(request: Request) -> laravel::Result<Response> {
    let _ = reader!(request);
    ok(crate::contract::openapi().clone())
}

/// `GET /mcp-tools.json`: the MCP tools `POST /mcp` serves (ui8kit/contract `mcp-tools.json`,
/// only the tools this site implements, without the `proposed` part).
pub async fn mcp_tools(request: Request) -> laravel::Result<Response> {
    let _ = reader!(request);
    ok(crate::contract::mcp_tools().clone())
}

// ---------------------------------------------------------------- writes

const MAX_BODY: usize = 1 << 20;

/// The request's token for a route that needs `scope`: 401 without a token, 403 without the scope.
async fn need(request: &Request, scope: &str) -> laravel::Result<Result<Token, Response>> {
    let tok = match token(request).await? {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(Err(unauthorized())),
        Err(response) => return Ok(Err(response)),
    };
    if !tok.can(scope) {
        return Ok(Err(problem(
            403,
            "forbidden",
            &format!("the token lacks the scope {scope}"),
            scope,
        )));
    }
    Ok(Ok(tok))
}

macro_rules! writer {
    ($request:expr, $scope:expr) => {
        match need(&$request, $scope).await? {
            Ok(t) => t,
            Err(response) => return Ok(response),
        }
    };
}

/// The JSON object a write carries.
fn body(request: &Request) -> Result<serde_json::Map<String, Value>, Response> {
    let bad = || {
        problem_of(&WriteProblem::invalid(
            "body",
            "the body must be a JSON object",
        ))
    };
    match request.json::<Value>() {
        Ok(Value::Object(m)) if serde_json::to_vec(&m).is_ok_and(|b| b.len() <= MAX_BODY) => Ok(m),
        _ => Err(bad()),
    }
}

macro_rules! input {
    ($request:expr) => {
        match body(&$request) {
            Ok(m) => m,
            Err(response) => return Ok(response),
        }
    };
}

fn problem_of(p: &WriteProblem) -> Response {
    Json(p.body()).with_status(p.status)
}

/// Who writes: the token, and through which door (`X-Buildy-Source`: studio or agent, else api).
fn actor(request: &Request, tok: &Token) -> Actor {
    let source = match request.header("x-buildy-source").map(str::trim) {
        Some("studio") => "studio",
        Some("agent") => "agent",
        _ => "api",
    };
    Actor {
        id: format!("token:{}", tok.id),
        source: source.to_owned(),
    }
}

/// `If-Match: "3"` or `W/"3"` (0 = none).
fn if_match(request: &Request) -> i64 {
    request
        .header("if-match")
        .map(str::trim)
        .map(|v| v.strip_prefix("W/").unwrap_or(v))
        .map(|v| v.trim_matches('"'))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

impl ManagedState {
    fn policy(&self) -> &'static str {
        if self.strict {
            "strict"
        } else {
            "last-write-wins"
        }
    }

    /// The answer of a write: the stored record with its new version as the ETag.
    fn written<T: Serialize>(
        &self,
        done: Result<T, Refused>,
        version: impl Fn(&T) -> i64,
        status: u16,
    ) -> Response {
        match done {
            Err(p) => problem_of(&p),
            Ok(v) => {
                let n = version(&v);
                let r = Json(v)
                    .with_status(status)
                    .with_header("x-buildy-conflict-policy", self.policy());
                if n > 0 {
                    r.with_header("etag", format!("W/\"{n}\""))
                } else {
                    r
                }
            }
        }
    }
}

fn gone(done: Result<(), Refused>) -> Response {
    match done {
        Ok(()) => ().into_response().with_status(204),
        Err(p) => problem_of(&p),
    }
}

pub async fn store_entry(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "entries:write");
    let input = input!(request);
    let done = state.create_entry(&actor(&request, &tok), &input).await?;
    Ok(state.written(done, |e| e.version, 201))
}

pub async fn put_entry(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "entries:write");
    let input = input!(request);
    let done = state
        .update_entry(&actor(&request, &tok), &id, &input, if_match(&request))
        .await?;
    Ok(state.written(done, |e| e.version, 200))
}

pub async fn destroy_entry(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "entries:write");
    let done = state
        .delete_entry(&actor(&request, &tok), &id, if_match(&request))
        .await?;
    Ok(gone(done))
}

pub async fn store_term(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "terms:write");
    let input = input!(request);
    let done = state.create_term(&actor(&request, &tok), &input).await?;
    Ok(state.written(done, |t| t.version, 201))
}

pub async fn put_term(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "terms:write");
    let input = input!(request);
    let done = state
        .update_term(&actor(&request, &tok), &id, &input, if_match(&request))
        .await?;
    Ok(state.written(done, |t| t.version, 200))
}

pub async fn destroy_term(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "terms:write");
    Ok(gone(state.delete_term(&actor(&request, &tok), &id).await?))
}

pub async fn store_comment(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "comments:write");
    let input = input!(request);
    let done = state.create_comment(&actor(&request, &tok), &input).await?;
    Ok(state.written(done, |c| c.version, 201))
}

pub async fn put_comment(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "comments:write");
    let input = input!(request);
    let done = state
        .update_comment(&actor(&request, &tok), &id, &input)
        .await?;
    Ok(state.written(done, |c| c.version, 200))
}

pub async fn destroy_comment(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "comments:write");
    Ok(gone(
        state.delete_comment(&actor(&request, &tok), &id).await?,
    ))
}

pub async fn put_menu(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "menus:write");
    let input = input!(request);
    let done = state
        .update_menu(&actor(&request, &tok), &id, &input)
        .await?;
    Ok(state.written(done, |_| 0, 200))
}

pub async fn put_settings(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "settings:write");
    let input = input!(request);
    let done = state
        .update_settings(&actor(&request, &tok), &input)
        .await?;
    Ok(state.written(done, |s| s.version, 200))
}

pub async fn setting(
    state: Inject<ManagedState>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let _tok = writer!(request, "settings:read");
    match state.setting(&key).await? {
        Some(s) => ok(s),
        None => Ok(not_found()),
    }
}

pub async fn put_setting(
    state: Inject<ManagedState>,
    Params(key): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "settings:write");
    let input = input!(request);
    let done = state
        .put_setting(&actor(&request, &tok), &key, &input, if_match(&request))
        .await?;
    Ok(state.written(done, |s| s.version, 200))
}

pub async fn content_types(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let _tok = writer!(request, "types:read");
    ok(state.types_of().await?)
}

pub async fn content_type(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let _tok = writer!(request, "types:read");
    match state.type_of(&id).await? {
        Some(t) => ok(t),
        None => Ok(not_found()),
    }
}

pub async fn store_content_type(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "types:write");
    let input = input!(request);
    let done = state.create_type(&actor(&request, &tok), &input).await?;
    Ok(state.written(done, |_| 0, 201))
}

pub async fn put_content_type(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "types:write");
    let input = input!(request);
    let done = state
        .update_type(&actor(&request, &tok), &id, &input)
        .await?;
    Ok(state.written(done, |_| 0, 200))
}

pub async fn destroy_content_type(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "types:write");
    Ok(gone(state.delete_type(&actor(&request, &tok), &id).await?))
}

/// `POST /revisions/{id}/restore` (`entries:write`): 200 when the entry was changed back, 201
/// when it was re-created.
pub async fn restore_revision(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "entries:write");
    let done = state
        .restore_revision(&actor(&request, &tok), &id, if_match(&request))
        .await?;
    let status = if matches!(done, Ok((_, true))) {
        201
    } else {
        200
    };
    Ok(state.written(done.map(|(e, _)| e), |e| e.version, status))
}

pub async fn revisions(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let _tok = writer!(request, "revisions:read");
    let q = query_of(&request);
    ok(state.revisions_of(&q.entry_id, q.page, q.per_page).await?)
}

pub async fn revision(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let _tok = writer!(request, "revisions:read");
    match state.revision(&id).await? {
        Some(r) => ok(r),
        None => Ok(not_found()),
    }
}

pub async fn graph(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let tok = writer!(request, "graph:read");
    ok(state.graph_of(tok.can("entries:read")).await?)
}

/// `GET /users`: the site's users (`users:read`; emails and identities are personal data).
pub async fn users(request: Request) -> laravel::Result<Response> {
    let _tok = writer!(request, "users:read");
    let q = query_of(&request);
    ok(crate::users::users_of(&q.role, &q.q, q.page, q.per_page).await?)
}

/// `GET /users/{id}`: one user (`users:read`).
pub async fn user(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
    let _tok = writer!(request, "users:read");
    match crate::users::user(&id).await? {
        Some(u) => ok(u),
        None => Ok(not_found()),
    }
}

/// `GET /roles`: the built-in roles with their scopes and panel capabilities (`users:read`).
pub async fn roles(request: Request) -> laravel::Result<Response> {
    let _tok = writer!(request, "users:read");
    ok(serde_json::json!({ "data": crate::users::roles() }))
}

/// `GET /orders` (commerce feature): orders with their lines, newest first (`orders:read`).
#[cfg(feature = "commerce")]
pub async fn orders(request: Request) -> laravel::Result<Response> {
    let _tok = writer!(request, "orders:read");
    let q = query_of(&request);
    ok(crate::commerce::orders_of(&q.status, &q.customer_email, &q.q, q.page, q.per_page).await?)
}

/// `GET /orders/{id}` (commerce feature): one order by id or number (`orders:read`).
#[cfg(feature = "commerce")]
pub async fn order(Params(id): Params<String>, request: Request) -> laravel::Result<Response> {
    let _tok = writer!(request, "orders:read");
    match crate::commerce::order(&id).await? {
        Some(o) => ok(o),
        None => Ok(not_found()),
    }
}

pub async fn media_list(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let _tok = writer!(request, "entries:read");
    let q = query_of(&request);
    ok(state.media_of(&q.q, q.page, q.per_page).await?)
}

pub async fn media_destroy(
    state: Inject<ManagedState>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "media:write");
    Ok(gone(state.delete_media(&actor(&request, &tok), &id).await?))
}

/// The multipart form of `POST /media`.
#[laravel::input]
#[validate(anyone)]
struct MediaForm {
    #[validate(required)]
    file: laravel::http::UploadedFile,
    alt: Option<String>,
}

/// `POST /media`: multipart (`file`, `alt`) or JSON `{filename, data (base64), alt}`.
pub async fn media_store(
    state: Inject<ManagedState>,
    request: Request,
) -> laravel::Result<Response> {
    let tok = writer!(request, "media:write");
    let who = actor(&request, &tok);
    let multipart = request.header("content-type").is_some_and(|c| {
        c.trim()
            .to_ascii_lowercase()
            .starts_with("multipart/form-data")
    });
    let (data, name, alt) = if multipart {
        let Ok(form) = request.validate::<MediaForm>().await else {
            return Ok(problem_of(&WriteProblem::invalid(
                "file",
                "send the image as the file field",
            )));
        };
        let bytes = form.file.bytes().await?;
        (
            bytes.to_vec(),
            form.file.client_name().to_owned(),
            form.alt.unwrap_or_default(),
        )
    } else {
        let Ok(Value::Object(m)) = request.json::<Value>() else {
            return Ok(problem_of(&WriteProblem::invalid(
                "body",
                "send multipart (file, alt) or JSON {filename, data: base64, alt}",
            )));
        };
        let text = |k: &str| {
            m.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let Some(data) = crate::media::decode_base64(&text("data")) else {
            return Ok(problem_of(&WriteProblem::invalid(
                "data",
                "data must be base64",
            )));
        };
        (data, text("filename"), text("alt"))
    };
    let done = state.upload_media(&who, &data, &name, &alt).await?;
    Ok(state.written(done, |_| 0, 201))
}

// ---------------------------------------------------------------- /mcp

async fn mcp_not_allowed() -> Response {
    Json(buildy_mcp::not_allowed())
        .into_response()
        .with_status(405)
        .with_header("allow", "POST")
}

pub async fn mcp(state: Inject<ManagedState>, request: Request) -> laravel::Result<Response> {
    let host = request.header("host").unwrap_or_default().to_owned();
    if !buildy_mcp::same_origin(request.header("origin").map(str::trim), &host) {
        return Ok(Json(buildy_mcp::cross_origin())
            .into_response()
            .with_status(403));
    }
    let tok = match token(&request).await? {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(unauthorized()),
        Err(response) => return Ok(response),
    };
    let reply = match request.json::<Value>() {
        Ok(message) => buildy_mcp::serve_value(&*state, &tok, &state.mcp_info(), message).await,
        Err(_) => buildy_mcp::parse_error(),
    };
    Ok(match reply.body {
        Some(body) => Json(body).into_response().with_status(reply.status),
        None => ().into_response().with_status(202),
    })
}
