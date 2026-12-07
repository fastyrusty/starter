//! `/mcp`: the Model Context Protocol over streamable HTTP on the site origin (stateless: every
//! POST is one JSON-RPC message or a batch, answered as `application/json`; no server-sent
//! stream, so GET and DELETE are 405). Same Bearer tokens and scopes as `/api/v1`, same
//! operations: the tools wrap the API's functions and answer the same records. The Go twin is
//! `internal/managed/mcp.go`.

use std::sync::LazyLock;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::ManagedState;
use crate::reads::Query;
use crate::tokens::Token;
use crate::writes::{Actor, Refused};

/// The endpoint.
pub const MCP_PATH: &str = "/mcp";
pub(crate) const MAX_MCP_BODY: usize = 10 << 20;

const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "This is the content of one website (BuildY managed mode, Codex v0.4.0 records). \
Read with list_entries / get_entry before you change anything; content is Markdown. \
For images: upload_media (PNG, JPEG or WebP, base64) answers a /media/... URL; put it in content as ![alt](url) or in metadata.cover_image. \
Every save bumps the entry's version and keeps a revision (list_revisions). New entries are drafts unless you set status: published.";

/// One MCP tool: its scope ("" = any valid token).
#[derive(Clone, Debug, Serialize)]
pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
    #[serde(skip)]
    pub scope: &'static str,
}

fn obj(props: &Value, required: &[&str]) -> Value {
    let mut s = json!({"type": "object", "properties": props, "additionalProperties": false});
    if !required.is_empty() {
        s["required"] = json!(required);
    }
    s
}

fn string(desc: &str) -> Value {
    json!({"type": "string", "description": desc})
}

fn integer(desc: &str) -> Value {
    json!({"type": "integer", "description": desc})
}

fn paged(mut props: Value) -> Value {
    props["page"] = integer("Page, from 1");
    props["per_page"] = integer("Records per page, at most 100 (default 50)");
    props
}

fn entry_schema() -> Value {
    json!({"type": "object", "description": "Contract entry fields to set (https://schema.buildy.tw/entry.schema.json): \
title, slug, status (draft|published|archived for posts), content (Markdown), excerpt, published_at (RFC 3339), pinned, order, \
terms [{taxonomy: category|tag, term_id}], metadata {cover_image: {value: \"/media/...\"}, author: {value}}. Only the fields you send change."})
}

fn tool(
    name: &'static str,
    title: &'static str,
    scope: &'static str,
    description: &'static str,
    input_schema: Value,
) -> Tool {
    Tool {
        name,
        title,
        description,
        input_schema,
        scope,
    }
}

static TOOLS: LazyLock<Vec<Tool>> = LazyLock::new(|| {
    let id = |what: &str| obj(&json!({"id": string(what)}), &["id"]);
    let free = json!({"type": "object"});
    vec![
        tool(
            "manifest",
            "Site manifest",
            "",
            "The record types this site serves (entry kinds, fields, taxonomies).",
            obj(&json!({}), &[]),
        ),
        tool(
            "list_entries",
            "List entries",
            "",
            "Entries (posts, pages, services, cases, content types), newest first. With entries:read: drafts too. Filters: kind, status, q (title).",
            obj(
                &paged(
                    json!({"kind": string("post, page, service, case or a content type"), "status": string("draft, published, archived"), "q": string("Title contains")}),
                ),
                &[],
            ),
        ),
        tool(
            "get_entry",
            "Get an entry",
            "",
            "One entry with its Markdown content and version.",
            id("Entry id"),
        ),
        tool(
            "create_entry",
            "Create an entry",
            "entries:write",
            "Create an entry: kind and title are required; content is Markdown (embed images uploaded with upload_media as ![alt](/media/...)). Status defaults to draft.",
            obj(&json!({"entry": entry_schema()}), &["entry"]),
        ),
        tool(
            "update_entry",
            "Update an entry",
            "entries:write",
            "Change the fields you send (the others stay). The save bumps the version and keeps a revision; the last save wins unless the site enforces versions (then a stale version is a conflict with a diff: read the entry again, merge, retry).",
            obj(
                &json!({"id": string("Entry id"), "entry": entry_schema(), "version": integer("The version you read (checked only when the site enforces versions)")}),
                &["id", "entry"],
            ),
        ),
        tool(
            "delete_entry",
            "Delete an entry",
            "entries:write",
            "Delete an entry (its last snapshot stays in the revisions).",
            id("Entry id"),
        ),
        tool(
            "upload_media",
            "Upload an image",
            "media:write",
            "Store a PNG, JPEG or WebP image (base64, at most 5 MB) in the site's media folder. Answers its public URL and a Markdown snippet to put in an entry's content or metadata.cover_image.",
            obj(
                &json!({"filename": string("Original file name, e.g. cover.png"), "data": string("The image bytes, base64 (a data: URL works too)"), "alt": string("Alternative text")}),
                &["data"],
            ),
        ),
        tool(
            "list_media",
            "List images",
            "entries:read",
            "The uploaded images, newest first (q: file name or alt contains), with their /media/... URL and Markdown snippet.",
            obj(
                &paged(json!({"q": string("File name or alt contains")})),
                &[],
            ),
        ),
        tool(
            "list_terms",
            "List terms",
            "",
            "Categories and tags (filter: taxonomy = category or tag).",
            obj(&paged(json!({"taxonomy": string("category or tag")})), &[]),
        ),
        tool(
            "get_term",
            "Get a term",
            "",
            "One category or tag.",
            id("Term id"),
        ),
        tool(
            "list_taxonomies",
            "List taxonomies",
            "",
            "The taxonomies with their terms.",
            obj(&json!({}), &[]),
        ),
        tool(
            "create_term",
            "Create a term",
            "terms:write",
            "Create a category or tag: {taxonomy_id: category|tag, name, slug?, description?}.",
            obj(&json!({"term": free}), &["term"]),
        ),
        tool(
            "update_term",
            "Update a term",
            "terms:write",
            "Change a term's name, slug or description.",
            obj(
                &json!({"id": string("Term id"), "term": free}),
                &["id", "term"],
            ),
        ),
        tool(
            "delete_term",
            "Delete a term",
            "terms:write",
            "Delete a category or tag.",
            id("Term id"),
        ),
        tool(
            "list_comments",
            "List comments",
            "",
            "Comments (approved; with comments:read every status: hold, spam). Filters: entry_id, status.",
            obj(
                &paged(
                    json!({"entry_id": string("Entry id"), "status": string("approved, hold or spam")}),
                ),
                &[],
            ),
        ),
        tool(
            "get_comment",
            "Get a comment",
            "",
            "One comment.",
            id("Comment id"),
        ),
        tool(
            "update_comment",
            "Moderate a comment",
            "comments:write",
            "Set a comment's status (approved, hold, spam) or content.",
            obj(
                &json!({"id": string("Comment id"), "comment": free}),
                &["id", "comment"],
            ),
        ),
        tool(
            "delete_comment",
            "Delete a comment",
            "comments:write",
            "Delete a comment.",
            id("Comment id"),
        ),
        tool(
            "list_menus",
            "List menus",
            "",
            "The site's menus (primary: published pages shown in the navigation).",
            obj(&json!({}), &[]),
        ),
        tool(
            "get_menu",
            "Get a menu",
            "",
            "One menu (primary).",
            obj(&json!({"id": string("primary")}), &["id"]),
        ),
        tool(
            "update_menu",
            "Update a menu",
            "menus:write",
            "Set the primary menu: {items: [{target: {kind: page, id}}]} in order.",
            obj(
                &json!({"id": string("primary"), "menu": free}),
                &["id", "menu"],
            ),
        ),
        tool(
            "get_settings",
            "Site settings",
            "",
            "Title, description and language.",
            obj(&json!({}), &[]),
        ),
        tool(
            "update_settings",
            "Update settings",
            "settings:write",
            "Set the site description.",
            obj(&json!({"settings": free}), &["settings"]),
        ),
        tool(
            "get_dictionary",
            "Dictionary",
            "",
            "The site's locale and messages.",
            obj(&json!({"locale": string("BCP 47 tag")}), &[]),
        ),
        tool(
            "list_revisions",
            "List revisions",
            "revisions:read",
            "Entry snapshots, newest first: one per save from any source (API, MCP, Studio, the built-in agent, the site admin).",
            obj(&paged(json!({"entry_id": string("Entry id")})), &[]),
        ),
        tool(
            "get_revision",
            "Get a revision",
            "revisions:read",
            "One revision with its entry snapshot.",
            id("Revision id"),
        ),
        tool(
            "get_graph",
            "Site graph",
            "graph:read",
            "The site's routes, record types, entries and terms as nodes, and how they connect (parent, type, menu, category, tag, internal link) as edges. Use it to find orphans, pages without links, or where a new article fits.",
            obj(&json!({}), &[]),
        ),
    ]
});

/// The MCP tools (names and scopes), for docs and tests.
#[must_use]
pub fn tools() -> &'static [Tool] {
    &TOOLS
}

fn arg_str(args: &Map<String, Value>, k: &str) -> String {
    args.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn arg_int(args: &Map<String, Value>, k: &str) -> i64 {
    args.get(k).and_then(Value::as_f64).map_or(0, |f| {
        #[allow(clippy::cast_possible_truncation)]
        let n = f as i64;
        n
    })
}

fn arg_obj(args: &Map<String, Value>, k: &str) -> Map<String, Value> {
    args.get(k)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn query_args(args: &Map<String, Value>) -> Query {
    let page = |k| usize::try_from(arg_int(args, k)).unwrap_or(0);
    Query {
        kind: arg_str(args, "kind"),
        status: arg_str(args, "status"),
        locale: arg_str(args, "locale"),
        q: arg_str(args, "q"),
        taxonomy: arg_str(args, "taxonomy"),
        entry_id: arg_str(args, "entry_id"),
        page: page("page"),
        per_page: page("per_page"),
        ..Query::default()
    }
}

/// Why a tool did not answer.
enum Fail {
    Refused(Refused),
    NotFound,
    Error,
}

type Run = Result<Value, Fail>;

fn value<T: Serialize>(v: &T) -> Run {
    serde_json::to_value(v).map_err(|_| Fail::Error)
}

fn read<T: Serialize>(r: laravel::Result<T>) -> Run {
    value(&r.map_err(|_| Fail::Error)?)
}

fn found<T: Serialize>(r: laravel::Result<Option<T>>) -> Run {
    match r.map_err(|_| Fail::Error)? {
        Some(v) => value(&v),
        None => Err(Fail::NotFound),
    }
}

fn done<T: Serialize>(r: laravel::Result<Result<T, Refused>>) -> Run {
    match r.map_err(|_| Fail::Error)? {
        Ok(v) => value(&v),
        Err(p) if p.status == 404 => Err(Fail::NotFound),
        Err(p) => Err(Fail::Refused(p)),
    }
}

fn deleted(id: &str, r: laravel::Result<Result<(), Refused>>) -> Run {
    done(r).map(|_| json!({"deleted": id}))
}

impl ManagedState {
    async fn run_tool(&self, name: &str, tok: &Token, args: &Map<String, Value>) -> Run {
        let who = Actor {
            id: format!("token:{}", tok.id),
            source: "mcp".into(),
        };
        let t = Some(tok);
        let id = arg_str(args, "id");
        match name {
            "manifest" => read(self.manifest().await),
            "list_entries" => read(self.list_entries(t, &query_args(args)).await),
            "get_entry" => found(self.get_entry(t, &id).await),
            "create_entry" => done(self.create_entry(&who, &arg_obj(args, "entry")).await),
            "update_entry" => done(
                self.update_entry(&who, &id, &arg_obj(args, "entry"), arg_int(args, "version"))
                    .await,
            ),
            "delete_entry" => deleted(&id, self.delete_entry(&who, &id, 0).await),
            "upload_media" => {
                let Some(data) = crate::media::decode_base64(&arg_str(args, "data")) else {
                    return Err(Fail::Refused(crate::writes::Problem::invalid(
                        "data",
                        "data must be base64",
                    )));
                };
                done(
                    self.upload_media(
                        &who,
                        &data,
                        &arg_str(args, "filename"),
                        &arg_str(args, "alt"),
                    )
                    .await,
                )
            }
            "list_media" => {
                let q = query_args(args);
                read(self.media_of(&q.q, q.page, q.per_page).await)
            }
            "list_terms" => read(self.list_terms(&query_args(args)).await),
            "get_term" => found(self.get_term(&id).await),
            "list_taxonomies" => read(self.taxonomies().await.map(|d| json!({"data": d}))),
            "create_term" => done(self.create_term(&who, &arg_obj(args, "term")).await),
            "update_term" => done(self.update_term(&who, &id, &arg_obj(args, "term"), 0).await),
            "delete_term" => deleted(&id, self.delete_term(&who, &id).await),
            "list_comments" => read(self.list_comments(t, &query_args(args)).await),
            "get_comment" => found(self.get_comment(t, &id).await),
            "update_comment" => done(
                self.update_comment(&who, &id, &arg_obj(args, "comment"))
                    .await,
            ),
            "delete_comment" => deleted(&id, self.delete_comment(&who, &id).await),
            "list_menus" => read(self.primary_menu().await.map(|m| json!({"data": [m]}))),
            "get_menu" if id == "primary" => read(self.primary_menu().await),
            "get_menu" => Err(Fail::NotFound),
            "update_menu" => done(self.update_menu(&who, &id, &arg_obj(args, "menu")).await),
            "get_settings" => read(self.settings().await),
            "update_settings" => done(self.update_settings(&who, &arg_obj(args, "settings")).await),
            "get_dictionary" => self
                .dictionary(&arg_str(args, "locale"))
                .ok_or(Fail::NotFound),
            "list_revisions" => {
                let q = query_args(args);
                read(self.revisions_of(&q.entry_id, q.page, q.per_page).await)
            }
            "get_revision" => found(self.revision(&id).await),
            "get_graph" => read(self.graph_of(tok.can("entries:read")).await),
            _ => Err(Fail::Error),
        }
    }

    /// Runs a tool: its result as structured content and JSON text, or a tool error.
    async fn call_tool(&self, tok: &Token, def: &Tool, args: &Map<String, Value>) -> Value {
        let tool_error = |v: Value, msg: &str| json!({"isError": true, "content": [{"type": "text", "text": format!("{msg}\n{v}")}], "structuredContent": v});
        if !def.scope.is_empty() && !tok.can(def.scope) {
            return tool_error(
                json!({"error": "forbidden", "message": format!("the token lacks the scope {}", def.scope), "scope": def.scope}),
                "forbidden",
            );
        }
        match self.run_tool(def.name, tok, args).await {
            Ok(v) => {
                let structured = if v.is_object() {
                    v.clone()
                } else {
                    json!({"data": v})
                };
                json!({"content": [{"type": "text", "text": v.to_string()}], "structuredContent": structured})
            }
            Err(Fail::NotFound) => tool_error(
                json!({"error": "not_found", "message": "no such record (or the token cannot see it)"}),
                "not found",
            ),
            Err(Fail::Refused(p)) => tool_error(p.body(), &p.message),
            Err(Fail::Error) => tool_error(
                json!({"error": "error", "message": "the site could not do it"}),
                "error",
            ),
        }
    }

    /// Answers one JSON-RPC message (`None` = a notification or a response: nothing to send).
    pub(crate) async fn mcp_handle(&self, tok: &Token, req: &Value) -> Option<Value> {
        let id = req.get("id").filter(|v| !v.is_null())?.clone();
        let ok = |result: Value| json!({"jsonrpc": "2.0", "id": id, "result": result});
        let err = |code: i64, message: &str| json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
        let method = req
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if req.get("jsonrpc").and_then(Value::as_str) != Some("2.0") || method.is_empty() {
            return Some(err(-32600, "invalid request"));
        }
        let params = req.get("params").cloned().unwrap_or(Value::Null);
        Some(match method {
            "initialize" => {
                let asked = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let v = VERSIONS
                    .iter()
                    .find(|v| **v == asked)
                    .unwrap_or(&VERSIONS[0]);
                ok(json!({
                    "protocolVersion": v,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "buildy-site", "title": self.site.name, "version": self.site.version},
                    "instructions": INSTRUCTIONS,
                }))
            }
            "ping" => ok(json!({})),
            "tools/list" => {
                let list: Vec<&Tool> = TOOLS
                    .iter()
                    .filter(|t| t.scope.is_empty() || tok.can(t.scope))
                    .collect();
                ok(json!({"tools": list}))
            }
            "tools/call" => {
                let Some(name) = params.get("name").and_then(Value::as_str) else {
                    return Some(err(-32602, "invalid params"));
                };
                let Some(def) = TOOLS.iter().find(|t| t.name == name) else {
                    return Some(err(-32602, &format!("unknown tool {name}")));
                };
                let args = params
                    .get("arguments")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                ok(self.call_tool(tok, def, &args).await)
            }
            _ => err(-32601, &format!("method not found: {method}")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_unique_name_and_a_known_scope() {
        let mut names: Vec<&str> = tools().iter().map(|t| t.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), tools().len());
        assert_eq!(tools().len(), 27);
        for t in tools() {
            assert!(
                t.scope.is_empty() || crate::SCOPES.contains(&t.scope),
                "{}",
                t.name
            );
            assert_eq!(t.input_schema["type"], "object");
        }
    }
}
