//! The ui8kit/contract documents this add-on serves, vendored in `crates/managed/contract`
//! (`scripts/contract-sync.sh <commit>` moves the pin): `openapi.json` and `mcp-tools.json`,
//! embedded and parsed once. The Go twin is `internal/managed/contract.go`.

use std::sync::OnceLock;

use serde_json::{Value, json};

use crate::PREFIX;

const OPENAPI: &str = include_str!("../contract/openapi.json");
const MCP_TOOLS: &str = include_str!("../contract/mcp-tools.json");

/// Routes of a commerce site (`orders:read`): served only by a build with the `commerce` feature.
#[cfg(not(feature = "commerce"))]
const COMMERCE_PATHS: &[&str] = &["/orders", "/orders/{id}"];
#[cfg(feature = "commerce")]
const COMMERCE_PATHS: &[&str] = &[];

/// The contract's OpenAPI document as this site serves it: `servers` = `/api/v1`; the order
/// routes only with the `commerce` feature.
pub(crate) fn openapi() -> &'static Value {
    static DOC: OnceLock<Value> = OnceLock::new();
    DOC.get_or_init(|| {
        let mut doc: Value = serde_json::from_str(OPENAPI).unwrap_or_else(|_| json!({}));
        doc["servers"] = json!([{"url": PREFIX}]);
        if let Some(paths) = doc.get_mut("paths").and_then(Value::as_object_mut) {
            for p in COMMERCE_PATHS {
                paths.remove(*p);
            }
        }
        doc
    })
}

/// The contract's MCP tools manifest as this site serves it: the tools `POST /mcp` implements
/// (the pinned buildytech/mcp contract), without the `proposed` part.
pub(crate) fn mcp_tools() -> &'static Value {
    static DOC: OnceLock<Value> = OnceLock::new();
    DOC.get_or_init(|| {
        let mut doc: Value = serde_json::from_str(MCP_TOOLS).unwrap_or_else(|_| json!({}));
        if let Some(o) = doc.as_object_mut() {
            o.remove("proposed");
        }
        let served: Vec<&str> = crate::mcp::tools()
            .iter()
            .map(|t| t.name.as_str())
            .collect();
        if let Some(tools) = doc.get_mut("tools").and_then(Value::as_array_mut) {
            tools.retain(|t| t["name"].as_str().is_some_and(|n| served.contains(&n)));
        }
        doc
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_vendored_documents_parse_and_match_the_mcp_contract() {
        let doc = super::openapi();
        assert_eq!(doc["openapi"], "3.1.0");
        assert!(doc["paths"]["/entries"].is_object() && doc["paths"]["/users"].is_object());
        assert_eq!(
            doc["paths"].get("/orders").is_some(),
            cfg!(feature = "commerce")
        );
        let tools = super::mcp_tools()["tools"].as_array().map(Vec::len);
        assert_eq!(tools, Some(crate::mcp::tools().len()));
        assert!(super::mcp_tools().get("proposed").is_none());
    }
}
