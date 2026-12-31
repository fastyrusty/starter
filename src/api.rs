//! Entity v3 REST API (/api/v1/*), native JSON-RPC MCP (/mcp), and /healthz.

use laravel::prelude::*;
use serde_json::{Map, Value, json};

use crate::auth::User;
use crate::http_util::{json_body, json_object_body, query_map};
use crate::tokens::{self, ApiToken, required_scope_for_collection};

/// Register /api/v1/*, /mcp, and /healthz routes (stateless, no CSRF).
pub fn routes(route: &mut Router) {
    route.get("/healthz", healthz);

    route.get("/api/v1/entity/model", get_model);
    route.get("/api/v1/entity/status", get_status);

    route.get("/api/v1/collections/{collection}", list_collection);
    route.post("/api/v1/collections/{collection}", create_record);
    route.get("/api/v1/collections/{collection}/{id}", get_record);
    route.patch("/api/v1/collections/{collection}/{id}", patch_record);
    route.delete("/api/v1/collections/{collection}/{id}", delete_record);

    route.get("/api/v1/users", list_users);
    route.get("/api/v1/users/{id}", get_user);

    route.post("/api/v1/tokens", create_api_token);
    route.delete("/api/v1/tokens/{id}", delete_api_token);

    route.post("/mcp", handle_mcp);
}

fn json_status(status: u16, body: Value) -> Response {
    Json(body).with_status(status)
}

async fn require_scope(req: &Request, needed: &str) -> Result<ApiToken, Response> {
    let token = match tokens::authenticate_bearer(req).await {
        Ok(Some(t)) => t,
        Ok(None) => {
            return Err(json_status(
                401,
                json!({ "error": "missing or invalid bearer token" }),
            ));
        }
        Err(e) => {
            return Err(json_status(500, json!({ "error": e.to_string() })));
        }
    };
    if !token.has_scope(needed) {
        return Err(json_status(
            403,
            json!({ "error": format!("missing required scope: {needed}") }),
        ));
    }
    Ok(token)
}

async fn healthz() -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let report = entity::bind(loaded).await?;
    let status = if report.ok { 200 } else { 503 };
    Ok(json_status(
        status,
        json!({
            "status": if report.ok { "ok" } else { "drift" },
            "engine": report.engine,
            "model": report.model_name,
            "fingerprint": report.fingerprint,
            "drift": !report.ok,
            "drift_reasons": report.drift_reasons,
        }),
    ))
}

async fn get_model() -> Response {
    let loaded = entity::embedded_model();
    Json(json!({
        "schema": entity::SCHEMA_URI,
        "version": loaded.model.version,
        "name": loaded.model.name,
        "fingerprint": loaded.fingerprint,
        "collections": loaded.model.collections,
    }))
    .into_response()
}

async fn get_status() -> laravel::Result<Response> {
    let report = entity::bind(entity::embedded_model()).await?;
    let status = if report.ok { 200 } else { 409 };
    Ok(json_status(status, json!(report)))
}

async fn list_collection(Params(name): Params<String>, req: Request) -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Ok(json_status(
            404,
            json!({ "error": format!("unknown collection: {name}") }),
        ));
    };
    let scope = required_scope_for_collection(&col.name, false);
    if let Err(resp) = require_scope(&req, scope).await {
        return Ok(resp);
    }
    let q = query_map(&req);
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(50);
    let offset = q
        .get("offset")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let params = entity::ListParams {
        limit,
        offset,
        status: q.get("status").cloned(),
        search: q.get("q").cloned(),
        ..Default::default()
    };
    let res = entity::list(col, &params).await?;
    Ok(Json(res).into_response())
}

async fn get_record(
    Params((name, id)): Params<(String, String)>,
    req: Request,
) -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Ok(json_status(
            404,
            json!({ "error": format!("unknown collection: {name}") }),
        ));
    };
    let scope = required_scope_for_collection(&col.name, false);
    if let Err(resp) = require_scope(&req, scope).await {
        return Ok(resp);
    }
    match entity::get(col, &id).await? {
        Some(rec) => Ok(Json(Value::Object(rec)).into_response()),
        None => Ok(json_status(404, json!({ "error": "record not found" }))),
    }
}

fn parse_body_object(req: &Request) -> Result<Map<String, Value>, Response> {
    json_object_body(req).map_err(|e| json_status(422, json!({ "error": e })))
}

async fn create_record(Params(name): Params<String>, req: Request) -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Ok(json_status(
            404,
            json!({ "error": format!("unknown collection: {name}") }),
        ));
    };
    let scope = required_scope_for_collection(&col.name, true);
    if let Err(resp) = require_scope(&req, scope).await {
        return Ok(resp);
    }
    let body = match parse_body_object(&req) {
        Ok(b) => b,
        Err(resp) => return Ok(resp),
    };
    match entity::create(loaded, col, &body).await {
        Ok(rec) => Ok(json_status(201, Value::Object(rec))),
        Err(e) => Ok(json_status(422, json!({ "error": e }))),
    }
}

async fn patch_record(
    Params((name, id)): Params<(String, String)>,
    req: Request,
) -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Ok(json_status(
            404,
            json!({ "error": format!("unknown collection: {name}") }),
        ));
    };
    let scope = required_scope_for_collection(&col.name, true);
    if let Err(resp) = require_scope(&req, scope).await {
        return Ok(resp);
    }
    let expected_version = req
        .header("if-match")
        .and_then(|s| s.trim_matches('"').parse::<i64>().ok());
    let body = match parse_body_object(&req) {
        Ok(b) => b,
        Err(resp) => return Ok(resp),
    };
    match entity::patch(loaded, col, &id, &body, expected_version).await {
        Ok(rec) => Ok(Json(Value::Object(rec)).into_response()),
        Err(e) if e.contains("version conflict") => Ok(json_status(409, json!({ "error": e }))),
        Err(e) if e.contains("not found") => Ok(json_status(404, json!({ "error": e }))),
        Err(e) => Ok(json_status(422, json!({ "error": e }))),
    }
}

async fn delete_record(
    Params((name, id)): Params<(String, String)>,
    req: Request,
) -> laravel::Result<Response> {
    let loaded = entity::embedded_model();
    let Some(col) = loaded.collection(&name) else {
        return Ok(json_status(
            404,
            json!({ "error": format!("unknown collection: {name}") }),
        ));
    };
    let scope = required_scope_for_collection(&col.name, true);
    if let Err(resp) = require_scope(&req, scope).await {
        return Ok(resp);
    }
    if entity::delete(col, &id).await? {
        Ok(Json(json!({ "deleted": true, "id": id })).into_response())
    } else {
        Ok(json_status(404, json!({ "error": "record not found" })))
    }
}

async fn list_users(req: Request) -> laravel::Result<Response> {
    if let Err(resp) = require_scope(&req, "users:read").await {
        return Ok(resp);
    }
    let users = User::list_all().await?;
    Ok(Json(json!({ "items": users })).into_response())
}

async fn get_user(Params(id): Params<String>, req: Request) -> laravel::Result<Response> {
    if let Err(resp) = require_scope(&req, "users:read").await {
        return Ok(resp);
    }
    match User::find(&id).await? {
        Some(u) => Ok(Json(u).into_response()),
        None => Ok(json_status(404, json!({ "error": "user not found" }))),
    }
}

async fn create_api_token(req: Request) -> laravel::Result<Response> {
    let caller = match require_scope(&req, "tokens:write").await {
        Ok(t) => t,
        Err(resp) => return Ok(resp),
    };
    let body = match parse_body_object(&req) {
        Ok(b) => b,
        Err(resp) => return Ok(resp),
    };
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("api-token");
    let scopes: Vec<String> = body
        .get("scopes")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let (tok, raw) = tokens::create_token(name, &scopes, caller.user_id).await?;
    Ok(json_status(
        201,
        json!({
            "id": tok.id,
            "name": tok.name,
            "scopes": tok.scopes,
            "token": raw,
            "created_at": tok.created_at,
        }),
    ))
}

async fn delete_api_token(Params(id): Params<String>, req: Request) -> laravel::Result<Response> {
    if let Err(resp) = require_scope(&req, "tokens:write").await {
        return Ok(resp);
    }
    if tokens::delete_token(&id).await? {
        Ok(Json(json!({ "deleted": true, "id": id })).into_response())
    } else {
        Ok(json_status(404, json!({ "error": "token not found" })))
    }
}

async fn handle_mcp(req: Request) -> laravel::Result<Response> {
    let token = match tokens::authenticate_bearer(&req).await? {
        Some(t) => t,
        None => {
            return Ok(json_status(
                401,
                json!({ "error": "missing or invalid bearer token" }),
            ));
        }
    };
    let rpc: Value = match json_body(&req) {
        Ok(v) => v,
        Err(e) => {
            return Ok(Json(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("parse error: {e}") }
            }))
            .into_response());
        }
    };
    let id = rpc.get("id").cloned().unwrap_or(Value::Null);
    let method = rpc.get("method").and_then(Value::as_str).unwrap_or("");
    let params = rpc.get("params").cloned().unwrap_or_else(|| json!({}));

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "fasty-entity-v3", "version": env!("CARGO_PKG_VERSION") }
        })),
        "tools/list" => Ok(json!({
            "tools": [
                { "name": "entity_model", "description": "Return Entity v3 model metadata and canonical fingerprint v3" },
                { "name": "entity_status", "description": "Run bind() and return live SQL schema drift status" },
                { "name": "list_records", "description": "List records in an Entity v3 collection" },
                { "name": "get_record", "description": "Get one record by collection and id" },
                { "name": "create_record", "description": "Validate and create a record in an Entity v3 collection" },
                { "name": "patch_record", "description": "Validate and patch a record in an Entity v3 collection" },
                { "name": "delete_record", "description": "Delete a record by collection and id" },
                { "name": "list_users", "description": "List users without password_hash (requires explicit users:read scope)" }
            ]
        })),
        "tools/call" => dispatch_mcp_tool(&token, &params).await,
        _ => Err((-32601, format!("method not found: {method}"))),
    };

    match result {
        Ok(res) => Ok(Json(json!({ "jsonrpc": "2.0", "id": id, "result": res })).into_response()),
        Err((code, msg)) => Ok(Json(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": msg },
        }))
        .into_response()),
    }
}

async fn dispatch_mcp_tool(token: &ApiToken, params: &Value) -> Result<Value, (i64, String)> {
    let tool = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let loaded = entity::embedded_model();

    let payload = match tool {
        "entity_model" => json!({
            "schema": entity::SCHEMA_URI,
            "name": loaded.model.name,
            "version": loaded.model.version,
            "fingerprint": loaded.fingerprint,
            "collections": loaded.model.collections.iter().map(|c| &c.name).collect::<Vec<_>>(),
        }),
        "entity_status" => {
            let report = entity::bind(loaded)
                .await
                .map_err(|e| (-32603, e.to_string()))?;
            json!(report)
        }
        "list_records" => {
            let name = args.get("collection").and_then(Value::as_str).unwrap_or("");
            let col = loaded
                .collection(name)
                .ok_or_else(|| (-32602, format!("unknown collection: {name}")))?;
            let scope = required_scope_for_collection(&col.name, false);
            if !token.has_scope(scope) {
                return Err((-32001, format!("missing required scope: {scope}")));
            }
            let res = entity::list(col, &entity::ListParams::default())
                .await
                .map_err(|e| (-32603, e.to_string()))?;
            json!(res)
        }
        "get_record" => {
            let name = args.get("collection").and_then(Value::as_str).unwrap_or("");
            let id = args.get("id").and_then(Value::as_str).unwrap_or("");
            let col = loaded
                .collection(name)
                .ok_or_else(|| (-32602, format!("unknown collection: {name}")))?;
            let scope = required_scope_for_collection(&col.name, false);
            if !token.has_scope(scope) {
                return Err((-32001, format!("missing required scope: {scope}")));
            }
            let rec = entity::get(col, id)
                .await
                .map_err(|e| (-32603, e.to_string()))?;
            json!(rec)
        }
        "create_record" => {
            let name = args.get("collection").and_then(Value::as_str).unwrap_or("");
            let data = args
                .get("data")
                .and_then(Value::as_object)
                .cloned()
                .ok_or_else(|| (-32602, "missing data object".to_owned()))?;
            let col = loaded
                .collection(name)
                .ok_or_else(|| (-32602, format!("unknown collection: {name}")))?;
            let scope = required_scope_for_collection(&col.name, true);
            if !token.has_scope(scope) {
                return Err((-32001, format!("missing required scope: {scope}")));
            }
            let rec = entity::create(loaded, col, &data)
                .await
                .map_err(|e| (-32602, e))?;
            Value::Object(rec)
        }
        "patch_record" => {
            let name = args.get("collection").and_then(Value::as_str).unwrap_or("");
            let id = args.get("id").and_then(Value::as_str).unwrap_or("");
            let data = args
                .get("data")
                .and_then(Value::as_object)
                .cloned()
                .ok_or_else(|| (-32602, "missing data object".to_owned()))?;
            let exp_ver = args.get("version").and_then(Value::as_i64);
            let col = loaded
                .collection(name)
                .ok_or_else(|| (-32602, format!("unknown collection: {name}")))?;
            let scope = required_scope_for_collection(&col.name, true);
            if !token.has_scope(scope) {
                return Err((-32001, format!("missing required scope: {scope}")));
            }
            let rec = entity::patch(loaded, col, id, &data, exp_ver)
                .await
                .map_err(|e| (-32602, e))?;
            Value::Object(rec)
        }
        "delete_record" => {
            let name = args.get("collection").and_then(Value::as_str).unwrap_or("");
            let id = args.get("id").and_then(Value::as_str).unwrap_or("");
            let col = loaded
                .collection(name)
                .ok_or_else(|| (-32602, format!("unknown collection: {name}")))?;
            let scope = required_scope_for_collection(&col.name, true);
            if !token.has_scope(scope) {
                return Err((-32001, format!("missing required scope: {scope}")));
            }
            let deleted = entity::delete(col, id)
                .await
                .map_err(|e| (-32603, e.to_string()))?;
            json!({ "deleted": deleted, "id": id })
        }
        "list_users" => {
            if !token.has_scope("users:read") {
                return Err((-32001, "missing required scope: users:read".to_owned()));
            }
            let users = User::list_all()
                .await
                .map_err(|e| (-32603, e.to_string()))?;
            json!({ "items": users })
        }
        other => return Err((-32602, format!("unknown tool: {other}"))),
    };

    Ok(json!({
        "content": [{ "type": "text", "text": payload.to_string() }],
        "structuredContent": payload,
    }))
}
