//! FastyRusty UI kit: MiniJinja macros (`ui::components`, `ui::icons`, `ui::layout`) and a precompiled
//! utility/component stylesheet, embedded in the binary. No Node toolchain at build or run time.
//!
//! Register [`UiServiceProvider`] before any provider that renders `ui::` views.

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::view::minijinja::Value;

pub struct UiServiceProvider;

impl ServiceProvider for UiServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.views().namespace("ui", laravel::embed!("views"));
        app.routing().assets("ui", laravel::embed!("public"));
        app.views().minijinja(|env| {
            env.add_filter("markdown", |text: Option<String>| {
                Value::from_safe_string(markdown(text.as_deref().unwrap_or("")))
            });
            env.add_filter("money", |cents: Option<i64>, currency: Option<String>| {
                money(cents.unwrap_or(0), currency.as_deref().unwrap_or("USD"))
            });
            env.add_filter("date", |value: Option<String>| {
                date(value.as_deref().unwrap_or(""))
            });
            env.add_function("asset_path", |namespace: String, file: String| {
                asset_path(&namespace, &file)
            });
            env.add_function("ui_asset", |file: String| ui_asset(&file));
        });
    }

    fn config(&self, config: &mut laravel::config::Config, env: &laravel::config::Env) {
        let prefix = env.get::<String>("ASSET_URL").unwrap_or_default();
        config.set(AssetUrl(prefix.trim().trim_end_matches('/').to_owned()));
    }
}

/// Optional prefix for public asset URLs, from the `ASSET_URL` environment variable, without a
/// trailing slash. Empty when the site is served from the origin root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetUrl(pub String);

/// A root-relative URL of a registered vendor asset, such as `/vendor/ui/ui.css?id=…`.
///
/// Laravel Rust's `vendor_asset()` returns an absolute URL with the request host. Behind a
/// preview proxy or a path-prefixed front, that host is the wrong origin, so CSS and JS fail
/// to load. This helper keeps only the path and query (and the cache-busting `id` hash). When
/// `ASSET_URL` is set, it is prepended (trailing slashes stripped), e.g. `/p/abc` plus
/// `/vendor/ui/ui.css?id=…` becomes `/p/abc/vendor/ui/ui.css?id=…`.
///
/// # Panics
///
/// Panics outside an application context, as `vendor_asset` does.
#[track_caller]
#[must_use]
pub fn asset_path(namespace: &str, file: &str) -> String {
    let relative = path_and_query(&laravel::url::vendor_asset(namespace, file));
    let config = laravel::config();
    let prefix = config
        .get::<AssetUrl>()
        .map(|url| url.0.as_str())
        .unwrap_or("");
    with_asset_prefix(&relative, prefix)
}

/// `asset_path("ui", file)` — the UI kit stylesheet and script.
#[track_caller]
#[must_use]
pub fn ui_asset(file: &str) -> String {
    asset_path("ui", file)
}

/// Path and query of an absolute URL, or a path returned as-is (with a leading slash).
pub(crate) fn path_and_query(url: &str) -> String {
    let rest = match url.find("://") {
        Some(index) => &url[index + 3..],
        None => {
            return if url.starts_with('/') {
                url.to_owned()
            } else {
                format!("/{url}")
            };
        }
    };
    match rest.find('/') {
        Some(index) => rest[index..].to_owned(),
        None => "/".to_owned(),
    }
}

/// Prepend `ASSET_URL` (already trimmed of a trailing slash) to a root-relative path.
pub(crate) fn with_asset_prefix(path: &str, prefix: &str) -> String {
    if prefix.is_empty() {
        path.to_owned()
    } else {
        format!("{prefix}{path}")
    }
}

/// Render Markdown to HTML. Raw HTML in the source is escaped, so user-authored text is safe.
pub fn markdown(source: &str) -> String {
    use pulldown_cmark::{Event, Options, Parser, html};
    let parser = Parser::new_ext(
        source,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    )
    .map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

/// Format integer minor units: `money(123456, "USD")` is `$1,234.56`.
pub fn money(cents: i64, currency: &str) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    let units = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, ch) in units.chars().enumerate() {
        if i > 0 && (units.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let symbol = match currency {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "RUB" => "₽",
        _ => "",
    };
    if symbol.is_empty() {
        format!("{sign}{grouped}.{:02} {currency}", abs % 100)
    } else {
        format!("{sign}{symbol}{grouped}.{:02}", abs % 100)
    }
}

/// Show the date part of an ISO-8601 value (`2026-12-04T10:00:00Z` → `2026-12-04`).
pub fn date(value: &str) -> String {
    value.get(..10).unwrap_or(value).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_money() {
        assert_eq!(money(123456, "USD"), "$1,234.56");
        assert_eq!(money(5, "EUR"), "€0.05");
        assert_eq!(money(-100000, "XYZ"), "-1,000.00 XYZ");
    }

    #[test]
    fn markdown_escapes_html() {
        let html = markdown("# Hi\n\n<script>alert(1)</script>");
        assert!(html.contains("<h1>Hi</h1>"));
        assert!(!html.contains("<script>"));
    }

    #[test]
    fn path_and_query_keeps_path_and_hash() {
        assert_eq!(
            path_and_query("http://127.0.0.1:8123/vendor/ui/ui.css?id=abc123"),
            "/vendor/ui/ui.css?id=abc123"
        );
        assert_eq!(
            path_and_query("https://example.com/vendor/ui/ui.js?id=fff"),
            "/vendor/ui/ui.js?id=fff"
        );
        assert_eq!(
            path_and_query("/vendor/ui/ui.css?id=already"),
            "/vendor/ui/ui.css?id=already"
        );
        assert_eq!(path_and_query("http://localhost:8000"), "/");
    }

    #[test]
    fn asset_url_prefix_is_applied() {
        assert_eq!(
            with_asset_prefix("/vendor/ui/ui.css?id=abc", ""),
            "/vendor/ui/ui.css?id=abc"
        );
        assert_eq!(
            with_asset_prefix("/vendor/ui/ui.css?id=abc", "/p/abc"),
            "/p/abc/vendor/ui/ui.css?id=abc"
        );
        assert_eq!(
            with_asset_prefix("/vendor/ui/ui.js?id=1", "https://cdn.example.com"),
            "https://cdn.example.com/vendor/ui/ui.js?id=1"
        );
    }
}
