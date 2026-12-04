//! FastyRusty UI kit: MiniJinja macros (`ui::components`, `ui::icons`, `ui::layout`) composed from the
//! UI8Kit primitives (`ui8kit_minijinja`, generated into `crates/ui8kit` by `npx ui8kit add`) and a
//! precompiled Tailwind v4 stylesheet (`assets/ui8kit.css`, built by `scripts/css.sh`), all embedded in
//! the binary. No Node toolchain at build or run time.
//!
//! Register [`UiServiceProvider`] before any provider that renders `ui::` views.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::view::minijinja::Value;

pub mod text;

/// Registers the `ui::` views, the UI8Kit templates and helpers, the `ui_text` dictionary, the
/// `markdown`/`money`/`date` filters, asset helpers, and the `/vendor/ui/` (script) and
/// `/vendor/ui8kit/` (stylesheet) assets.
pub struct UiServiceProvider;

impl ServiceProvider for UiServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.views().namespace("ui", laravel::embed!("views"));
        app.routing().assets("ui", laravel::embed!("public"));
        app.routing().assets("ui8kit", laravel::embed!("assets"));
        app.views().minijinja(ui8kit_minijinja::register);
        app.views().minijinja(|env| {
            env.add_global("ui_text", Value::from_iter(text::EN.iter().copied()));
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

/// Render Markdown to safe HTML: `pulldown-cmark`, then the [`ammonia`] sanitizer.
///
/// Raw HTML in the source is shown as text. The sanitizer then keeps only safe tags and
/// attributes and drops unsafe URL schemes (`javascript:`, `data:`, `vbscript:`, ...), so
/// user-authored text cannot run scripts. Links get `rel="nofollow noopener noreferrer"`;
/// absolute `http(s)://` links also open in a new window (`target="_blank"`).
#[must_use]
pub fn markdown(source: &str) -> String {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
    let mut external = Vec::new();
    let parser = Parser::new_ext(
        source,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    )
    .map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        Event::Start(Tag::Link {
            ref dest_url,
            ref title,
            ..
        }) => {
            let is_external = is_external_url(dest_url);
            external.push(is_external);
            if !is_external {
                return event;
            }
            let title = if title.is_empty() {
                String::new()
            } else {
                format!(r#" title="{}""#, escape_attr(title))
            };
            Event::InlineHtml(
                format!(
                    r#"<a href="{}"{title} target="_blank">"#,
                    escape_attr(dest_url)
                )
                .into(),
            )
        }
        Event::End(TagEnd::Link) if external.pop() == Some(true) => {
            Event::InlineHtml("</a>".into())
        }
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, parser);
    sanitizer().clean(&out).to_string()
}

/// The HTML policy for rendered Markdown (like bluemonday's UGC policy with
/// `RequireNoFollowOnLinks` and target `_blank` on fully qualified links).
fn sanitizer() -> &'static ammonia::Builder<'static> {
    static POLICY: std::sync::LazyLock<ammonia::Builder<'static>> =
        std::sync::LazyLock::new(|| {
            let mut policy = ammonia::Builder::default();
            policy
                .url_schemes(["http", "https", "mailto", "tel"].into_iter().collect())
                .link_rel(Some("nofollow noopener noreferrer"))
                .add_tag_attributes("a", ["target"])
                .attribute_filter(|element, attribute, value| {
                    if element == "a" && attribute == "target" && value != "_blank" {
                        None
                    } else {
                        Some(value.into())
                    }
                });
            policy
        });
    &POLICY
}

/// `https://…`, `http://…` or protocol-relative `//…` links leave the site.
fn is_external_url(url: &str) -> bool {
    let lower = url.trim_start().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("//")
}

fn escape_attr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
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
mod render_tests;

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

    /// No real tag in the output may script: unsafe tags, URL schemes or event handlers.
    fn assert_no_script(source: &str) {
        let html = markdown(source).to_ascii_lowercase();
        for tag in html.split('<').skip(1) {
            let tag = tag.split('>').next().unwrap_or("");
            let name = tag.split([' ', '/']).next().unwrap_or("");
            assert!(
                !matches!(
                    name,
                    "script" | "iframe" | "object" | "embed" | "svg" | "style"
                ),
                "{source:?} rendered <{tag}>: {html}"
            );
            // Attribute names outside quoted values: no event handlers.
            let names: String = tag.split('"').step_by(2).collect();
            assert!(
                !names.contains(" on") && !names.contains("\ton"),
                "{source:?} rendered <{tag}>: {html}"
            );
            for attr in ["href=\"", "src=\""] {
                if let Some(start) = tag.find(attr) {
                    let value = tag[start + attr.len()..].trim_start();
                    for bad in ["javascript:", "vbscript:", "data:"] {
                        assert!(
                            !value.starts_with(bad),
                            "{source:?} rendered <{tag}>: {html}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn markdown_drops_unsafe_urls_and_html() {
        for source in [
            "[x](javascript:alert(1))",
            "[x](JaVaScRiPt:alert(1))",
            "[x](  javascript:alert(1))",
            "[x](&#106;avascript:alert(1))",
            "[x](&#x6A;avascript&colon;alert(1))",
            "[x](java\tscript:alert(1))",
            "[x](vbscript:msgbox(1))",
            "[x](data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==)",
            "![x](javascript:alert(1))",
            "![x](data:image/svg+xml,<svg onload=alert(1)>)",
            "<javascript:alert(1)>",
            "[x][r]\n\n[r]: javascript:alert(1)",
            "<img src=x onerror=alert(1)>",
            "<a href=\"javascript:alert(1)\">x</a>",
            "<iframe src=\"https://evil.example\"></iframe>",
            "<scr<script>ipt>alert(1)</script>",
            "[x](https://ok.example \"\\\" onclick=\\\"alert(1)\")",
        ] {
            assert_no_script(source);
        }
    }

    #[test]
    fn markdown_external_links_open_safely() {
        let html = markdown("[site](https://example.com/a?b=1&c=2 \"Title\")");
        assert!(
            html.contains(r#"href="https://example.com/a?b=1&amp;c=2""#),
            "{html}"
        );
        assert!(html.contains(r#"target="_blank""#), "{html}");
        assert!(
            html.contains(r#"rel="nofollow noopener noreferrer""#),
            "{html}"
        );
        assert!(html.contains(r#"title="Title""#), "{html}");
        assert!(html.contains(">site</a>"), "{html}");

        let internal = markdown("[about](/p/about) and [mail](mailto:a@example.com)");
        assert!(internal.contains(r#"href="/p/about""#), "{internal}");
        assert!(
            internal.contains(r#"href="mailto:a@example.com""#),
            "{internal}"
        );
        assert!(!internal.contains("target="), "{internal}");
        assert!(internal.contains("nofollow"), "{internal}");
    }

    #[test]
    fn markdown_keeps_formatting() {
        let html = markdown(
            "## Title\n\n**bold** _it_ `code` ~~old~~\n\n- a\n- b\n\n```\nfn main() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n![alt](/media/x.png)",
        );
        for want in [
            "<h2>Title</h2>",
            "<strong>bold</strong>",
            "<em>it</em>",
            "<code>code</code>",
            "<del>old</del>",
            "<li>a</li>",
            "<pre><code>fn main() {}",
            "<table>",
            r#"<img src="/media/x.png" alt="alt">"#,
        ] {
            assert!(html.contains(want), "missing {want}: {html}");
        }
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
