//! `/mcp`: the Model Context Protocol over streamable HTTP on the site origin. The tools, their
//! descriptions, arguments and scopes, the protocol versions and the instructions come from the
//! BuildY MCP contract (`github.com/buildytech/mcp`, `contract/tools.json`); the transport
//! (JSON-RPC, batches, notifications, the scope check, tool errors) is its `buildy-mcp` crate. This
//! file only maps each contract tool to the API function that answers it: same Bearer tokens and
//! scopes as `/api/v1`, same records. A new tool goes into the contract first (see that
//! repository's SKILL.md). The Go twin is `internal/managed/mcp.go`.

use buildy_mcp::{Failure, Handlers, Outcome, arg_int, arg_obj, arg_str};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::ManagedState;
use crate::reads::Query;
use crate::tokens::Token;
use crate::writes::{Actor, Refused};

/// The endpoint.
pub const MCP_PATH: &str = buildy_mcp::PATH;

/// One contract tool (name, title, description, scope, recommended flag, input schema).
pub type Tool = buildy_mcp::Tool;

/// The contract's MCP tools, for docs and tests.
#[must_use]
pub fn tools() -> &'static [Tool] {
    &buildy_mcp::contract().tools
}

/// The tool names `run_tool` answers (checked against the contract in a test).
#[cfg(test)]
pub(crate) const HANDLED: &[&str] = &[
    "manifest",
    "list_entries",
    "get_entry",
    "create_entry",
    "update_entry",
    "delete_entry",
    "upload_media",
    "list_media",
    "list_terms",
    "get_term",
    "list_taxonomies",
    "create_term",
    "update_term",
    "delete_term",
    "list_comments",
    "get_comment",
    "create_comment",
    "update_comment",
    "delete_comment",
    "list_menus",
    "get_menu",
    "update_menu",
    "get_settings",
    "update_settings",
    "get_dictionary",
    "list_revisions",
    "get_revision",
    "get_graph",
    "list_content_types",
    "get_content_type",
    "create_content_type",
    "update_content_type",
    "delete_content_type",
    "restore_revision",
    "delete_media",
    "get_setting",
    "set_setting",
];

impl buildy_mcp::Token for Token {
    fn can(&self, scope: &str) -> bool {
        Token::can(self, scope)
    }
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

/// The arguments without `id` (the REST body of a `PUT /{id}`).
fn body_of(args: &Map<String, Value>) -> Map<String, Value> {
    let mut body = args.clone();
    body.remove("id");
    body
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
            "create_comment" => done(self.create_comment(&who, args).await),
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
            "list_content_types" => read(self.types_of().await),
            "get_content_type" => found(self.type_of(&id).await),
            "create_content_type" => done(self.create_type(&who, args).await),
            "update_content_type" => done(self.update_type(&who, &id, &body_of(args)).await),
            "delete_content_type" => deleted(&id, self.delete_type(&who, &id).await),
            "restore_revision" => done(
                self.restore_revision(&who, &id, arg_int(args, "version"))
                    .await
                    .map(|r| r.map(|(entry, _)| entry)),
            ),
            "delete_media" => deleted(&id, self.delete_media(&who, &id).await),
            "get_setting" => found(self.setting(&arg_str(args, "key")).await),
            "set_setting" => {
                let key = arg_str(args, "key");
                done(
                    self.put_setting(&who, &key, args, arg_int(args, "version"))
                        .await,
                )
            }
            _ => Err(Fail::Error),
        }
    }
}

impl Handlers<Token> for ManagedState {
    async fn call(&self, tok: &Token, name: &str, args: &Map<String, Value>) -> Outcome {
        self.run_tool(name, tok, args).await.map_err(|f| match f {
            Fail::NotFound => Failure::NotFound,
            Fail::Refused(p) => Failure::Refused {
                body: p.body(),
                message: p.message,
            },
            Fail::Error => Failure::Error,
        })
    }
}

impl ManagedState {
    /// The site's name and version for `serverInfo`.
    pub(crate) fn mcp_info(&self) -> buildy_mcp::Info {
        buildy_mcp::Info {
            title: self.site.name.clone(),
            version: self.site.version.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_links_are_site_paths_or_http_urls() {
        for ok in [
            "/contact",
            "/p/about?x=1",
            "https://example.com",
            "http://example.com/docs",
        ] {
            assert!(crate::writes::href_ok(ok), "{ok}");
        }
        for bad in [
            "javascript:alert(1)",
            "//evil.example",
            "ftp://example.com/x",
            "relative/path",
            "https://",
            "/a b",
        ] {
            assert!(!crate::writes::href_ok(bad), "{bad}");
        }
    }

    #[test]
    fn the_handlers_cover_the_contract() {
        assert_eq!(buildy_mcp::check_handlers(HANDLED), Ok(()));
        assert_eq!(tools().len(), 37);
        for t in tools() {
            assert!(
                t.scope.is_empty() || crate::SCOPES.contains(&t.scope.as_str()),
                "{}",
                t.name
            );
        }
    }
}
