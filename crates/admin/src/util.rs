//! Small helpers shared by the panel and by applications (ids, timestamps, slugs).

/// A new ULID as text: sortable by creation time, 26 chars, portable across SQLite and Postgres.
pub fn new_id() -> String {
    ulid::Ulid::new().to_string()
}

/// The current time as ISO-8601 UTC with second precision: `2026-12-04T01:45:00Z`.
pub fn now() -> String {
    laravel::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// `"Hello, World!"` → `"hello-world"`. ASCII only; other letters are dropped.
pub fn slugify(text: &str) -> String {
    let mut slug = String::with_capacity(text.len());
    let mut dash = false;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !slug.is_empty() {
            slug.push('-');
            dash = true;
        }
    }
    slug.trim_end_matches('-').to_owned()
}

/// Whether `text` is a slug: `[a-z0-9-]+`.
pub fn is_slug(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !text.starts_with('-')
        && !text.ends_with('-')
}

/// Only plain SQL identifiers may name tables and columns built from resource definitions.
pub fn is_identifier(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 63
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && !text.as_bytes()[0].is_ascii_digit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slugify("Hello, World!"), "hello-world");
        assert_eq!(slugify("  Rust & Laravel 2026 "), "rust-laravel-2026");
        assert!(is_slug("a-b-1"));
        assert!(!is_slug("A b"));
        assert!(is_identifier("content_records"));
        assert!(!is_identifier("x; drop table"));
    }
}
