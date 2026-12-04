//! `/ui8kit`: a showcase of the UI8Kit registry blocks (installed in `crates/ui8kit/blocks`) rendered
//! by this app's MiniJinja engine. The page data is `resources/ui8kit/page.json`: one entry per
//! block, `{"template": "blocks/<name>.html", "p": {..props from the registry docs..}}`.

use laravel::prelude::*;
use laravel::view::View;

/// The blocks of the page with their props (`p`), in order.
const PAGE: &str = include_str!("../resources/ui8kit/page.json");

/// The parsed block list (an empty list if the embedded JSON were invalid; a test guards it).
#[must_use]
pub fn blocks() -> serde_json::Value {
    serde_json::from_str(PAGE).unwrap_or_else(|_| serde_json::Value::Array(Vec::new()))
}

/// Registers `GET /ui8kit`.
pub fn routes(route: &mut Router) {
    route.get("/ui8kit", page);
}

/// The showcase page.
pub async fn page() -> laravel::Result<View> {
    Ok(view(
        "site::ui8kit",
        serde_json::json!({ "blocks": blocks() }),
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn page_json_lists_registry_blocks() {
        let blocks = super::blocks();
        let list = blocks.as_array().map(Vec::as_slice).unwrap_or_default();
        assert_eq!(list.len(), 10);
        for b in list {
            let template = b["template"].as_str().unwrap_or_default();
            assert!(
                template.starts_with("blocks/") && template.ends_with(".html"),
                "{template}"
            );
            assert!(b["p"].is_object(), "{template}: props");
        }
    }
}
