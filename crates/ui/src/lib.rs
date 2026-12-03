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
        });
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
}
