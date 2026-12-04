//! Turning submitted input into database values, checked against a field schema.
//!
//! Static resources validate first with their typed `#[laravel::input]` struct; dynamic content
//! types have only their schema. Both then pass through [`coerce`], which normalizes values to
//! the portable storage format (see `docs/contracts.md`): text, integers (money in minor units,
//! booleans as 0/1), ISO-8601 UTC text dates, JSON as text.

use laravel::validation::InvalidInput;
use serde_json::{Map, Value};

use crate::schema::{Field, FieldType};
use crate::util::{is_slug, slugify};

/// A record as JSON: column → value.
pub type Record = Map<String, Value>;

fn text_of(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::Null => None,
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_owned())
        }
        Value::Bool(b) => Some(if *b { "1".into() } else { "0".into() }),
        Value::Number(n) => Some(n.to_string()),
        Value::Array(items) => items.last().and_then(|v| text_of(Some(v))),
        other => Some(other.to_string()),
    }
}

fn list_of(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(|v| text_of(Some(v))).collect(),
        Some(Value::Object(map)) => map.values().filter_map(|v| text_of(Some(v))).collect(),
        Some(Value::String(s)) if s.trim_start().starts_with('[') => {
            serde_json::from_str::<Vec<Value>>(s)
                .map(|items| items.iter().filter_map(|v| text_of(Some(v))).collect())
                .unwrap_or_default()
        }
        Some(Value::String(s)) => s
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// Parse `12.34`, `12,34`, `1,250.50`, `1 250,50` or `12` into minor units (cents).
/// The last `.` or `,` followed by one or two digits is the decimal separator; other
/// separators group thousands.
pub fn parse_money(text: &str) -> Option<i64> {
    let cleaned: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',' || *c == '-')
        .collect();
    let negative = cleaned.starts_with('-');
    let cleaned = cleaned.trim_start_matches('-');
    if cleaned.is_empty() || cleaned.contains('-') {
        return None;
    }
    let (units, frac) = match cleaned.rfind(['.', ',']) {
        Some(i) if cleaned.len() - i - 1 <= 2 => (&cleaned[..i], &cleaned[i + 1..]),
        _ => (cleaned, ""),
    };
    // Thousands groups must be exactly three digits.
    let groups: Vec<&str> = units.split(['.', ',']).collect();
    if groups.len() > 1 && groups.iter().skip(1).any(|g| g.len() != 3) {
        return None;
    }
    let units: String = groups.concat();
    if units.is_empty() && frac.is_empty() {
        return None;
    }
    let units: i64 = if units.is_empty() {
        0
    } else {
        units.parse().ok()?
    };
    let frac: i64 = format!("{frac:0<2}").parse().ok()?;
    let cents = units.checked_mul(100)?.checked_add(frac)?;
    Some(if negative { -cents } else { cents })
}

fn valid_date(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && text[..4].parse::<u16>().is_ok()
        && matches!(text[5..7].parse::<u8>(), Ok(1..=12))
        && matches!(text[8..10].parse::<u8>(), Ok(1..=31))
}

/// Accept `YYYY-MM-DDTHH:MM[:SS][Z]` and return `YYYY-MM-DDTHH:MM:SSZ`.
fn normalize_datetime(text: &str) -> Option<String> {
    let text = text.trim_end_matches('Z').replace(' ', "T");
    let (date, time) = text.split_once('T')?;
    if !valid_date(date) {
        return None;
    }
    let parts: Vec<&str> = time.split(':').collect();
    let (h, m, s) = match parts.as_slice() {
        [h, m] => (*h, *m, "00"),
        [h, m, s] => (*h, *m, s.get(..2).unwrap_or("00")),
        _ => return None,
    };
    let (h, m, s): (u8, u8, u8) = (h.parse().ok()?, m.parse().ok()?, s.parse().ok()?);
    (h < 24 && m < 60 && s < 60).then(|| format!("{date}T{h:02}:{m:02}:{s:02}Z"))
}

/// Validate `input` against `fields` and return the values to store, keyed by field name.
/// Fields missing from the schema are dropped, so a request can't write columns it wasn't shown.
pub fn coerce(fields: &[Field], input: &Record) -> Result<Record, InvalidInput> {
    let mut errors = InvalidInput::new();
    let mut out = Record::new();

    for field in fields {
        let raw = input.get(&field.name);
        let label = &field.label;
        let value: Value = match field.kind {
            FieldType::Boolean => {
                let on = matches!(text_of(raw).as_deref(), Some("1" | "on" | "true" | "yes"));
                Value::from(i64::from(on))
            }
            FieldType::RelationMany => {
                let ids = list_of(raw);
                if field.required && ids.is_empty() {
                    errors.add(
                        field.name.clone(),
                        format!("Choose at least one {}.", label.to_lowercase()),
                    );
                }
                Value::String(serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into()))
            }
            _ => {
                let mut text = text_of(raw);
                if text.is_none()
                    && field.kind == FieldType::Slug
                    && let Some(source) = field.source.as_ref().and_then(|s| text_of(input.get(s)))
                {
                    text = Some(slugify(&source));
                }
                if text.is_none()
                    && let Some(default) = &field.default
                {
                    text = text_of(Some(default));
                }
                match text {
                    None => {
                        if field.required {
                            errors.add(
                                field.name.clone(),
                                format!("The {} field is required.", label.to_lowercase()),
                            );
                        }
                        // Empty text stays an empty string so `NOT NULL DEFAULT ''` columns
                        // accept it; other kinds (numbers, dates, relations) become NULL.
                        if matches!(
                            field.kind,
                            FieldType::Text
                                | FieldType::Email
                                | FieldType::Url
                                | FieldType::Textarea
                                | FieldType::Markdown
                                | FieldType::Color
                        ) {
                            Value::String(String::new())
                        } else {
                            Value::Null
                        }
                    }
                    Some(text) => match check(field, &text) {
                        Ok(value) => value,
                        Err(message) => {
                            errors.add(field.name.clone(), message);
                            Value::Null
                        }
                    },
                }
            }
        };
        out.insert(field.name.clone(), value);
    }

    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

fn check(field: &Field, text: &str) -> Result<Value, String> {
    let label = field.label.to_lowercase();
    if let Some(max) = field.max_length
        && text.chars().count() > max
    {
        return Err(format!(
            "The {label} may not be longer than {max} characters."
        ));
    }
    let bounds = |n: f64| -> Result<(), String> {
        if field.min.is_some_and(|min| n < min) {
            return Err(format!(
                "The {label} must be at least {}.",
                field.min.unwrap_or_default()
            ));
        }
        if field.max.is_some_and(|max| n > max) {
            return Err(format!(
                "The {label} may not be greater than {}.",
                field.max.unwrap_or_default()
            ));
        }
        Ok(())
    };
    Ok(match field.kind {
        FieldType::Email => {
            let ok = text
                .split_once('@')
                .is_some_and(|(a, d)| !a.is_empty() && d.contains('.') && !text.contains(' '));
            if !ok {
                return Err(format!("The {label} must be a valid email address."));
            }
            Value::String(text.to_lowercase())
        }
        FieldType::Url => {
            if !(text.starts_with("https://")
                || text.starts_with("http://")
                || text.starts_with('/'))
            {
                return Err(format!(
                    "The {label} must start with https://, http:// or /."
                ));
            }
            Value::String(text.to_owned())
        }
        FieldType::Image | FieldType::File => {
            if !(text.starts_with("/media/")
                || text.starts_with("https://")
                || text.starts_with("http://"))
            {
                return Err(format!(
                    "The {label} must be a /media/ path or an http(s) URL."
                ));
            }
            Value::String(text.to_owned())
        }
        FieldType::Number => {
            let n: f64 = text
                .parse()
                .map_err(|_| format!("The {label} must be a number."))?;
            bounds(n)?;
            if n.fract() == 0.0 && n.abs() < 9.0e15 {
                Value::from(n as i64)
            } else {
                Value::from(n)
            }
        }
        FieldType::Money => {
            let cents = parse_money(text)
                .ok_or_else(|| format!("The {label} must be an amount like 12.50."))?;
            bounds(cents as f64 / 100.0)?;
            Value::from(cents)
        }
        FieldType::Select => {
            if !field.options.is_empty() && !field.options.iter().any(|o| o.value == text) {
                return Err(format!("The selected {label} is invalid."));
            }
            Value::String(text.to_owned())
        }
        FieldType::Date => {
            let date = text.get(..10).unwrap_or(text);
            if !valid_date(date) {
                return Err(format!("The {label} must be a date (YYYY-MM-DD)."));
            }
            Value::String(date.to_owned())
        }
        FieldType::Datetime => Value::String(
            normalize_datetime(text)
                .ok_or_else(|| format!("The {label} must be a date and time."))?,
        ),
        FieldType::Slug => {
            let slug = text.to_lowercase();
            if !is_slug(&slug) {
                return Err(format!(
                    "The {label} may contain only lowercase letters, digits and dashes."
                ));
            }
            Value::String(slug)
        }
        FieldType::Json => {
            serde_json::from_str::<Value>(text)
                .map_err(|_| format!("The {label} must be valid JSON."))?;
            Value::String(text.to_owned())
        }
        FieldType::Color => {
            let ok = text.len() == 7
                && text.starts_with('#')
                && text[1..].bytes().all(|b| b.is_ascii_hexdigit());
            if !ok {
                return Err(format!("The {label} must be a hex color like #1a2b3c."));
            }
            Value::String(text.to_lowercase())
        }
        _ => Value::String(text.to_owned()),
    })
}

/// The value to show in a form input for a stored value.
pub fn form_value(field: &Field, stored: Option<&Value>) -> Value {
    let stored = stored.cloned().unwrap_or(Value::Null);
    match field.kind {
        FieldType::Money => match stored.as_i64() {
            Some(cents) => Value::String(format!("{}.{:02}", cents / 100, (cents % 100).abs())),
            None => Value::String(String::new()),
        },
        FieldType::Boolean => {
            Value::Bool(matches!(stored.as_i64(), Some(1)) || stored == Value::Bool(true))
        }
        FieldType::RelationMany => Value::from(list_of(Some(&stored))),
        FieldType::Datetime => Value::String(
            stored
                .as_str()
                .map(|s| s.trim_end_matches('Z').get(..16).unwrap_or(s).to_owned())
                .unwrap_or_default(),
        ),
        _ => match stored {
            Value::Null => field
                .default
                .clone()
                .map(|d| Value::String(text_of(Some(&d)).unwrap_or_default()))
                .unwrap_or(Value::String(String::new())),
            Value::String(_) => stored,
            other => Value::String(other.to_string()),
        },
    }
}

/// Ids from a relation-many value (JSON array or text).
pub fn ids_of(value: Option<&Value>) -> Vec<String> {
    list_of(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Field, choices};
    use serde_json::json;

    fn input(v: Value) -> Record {
        match v {
            Value::Object(map) => map,
            other => panic!("test input must be an object, got {other}"),
        }
    }

    #[test]
    fn coerces_and_validates() {
        let fields = vec![
            Field::text("title").required(),
            Field::slug("slug", "title"),
            Field::money("price"),
            Field::boolean("featured"),
            Field::select(
                "status",
                choices(&[("draft", "Draft"), ("published", "Published")]),
            ),
            Field::date("due"),
        ];
        let out = coerce(&fields, &input(json!({"title": "Hello World", "price": "12.5", "featured": "on", "status": "draft", "due": "2026-12-04", "evil": "x"}))).unwrap();
        assert_eq!(out["slug"], json!("hello-world"));
        assert_eq!(out["price"], json!(1250));
        assert_eq!(out["featured"], json!(1));
        assert!(!out.contains_key("evil"));

        let err = coerce(
            &fields,
            &input(json!({"status": "nope", "due": "2026-13-01"})),
        )
        .unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn money_parsing() {
        assert_eq!(parse_money("12.34"), Some(1234));
        assert_eq!(parse_money("12,3"), Some(1230));
        assert_eq!(parse_money("7"), Some(700));
        assert_eq!(parse_money("1.234"), Some(123_400));
        assert_eq!(parse_money("1,250.50"), Some(125_050));
        assert_eq!(parse_money("1 250,5"), Some(125_050));
        assert_eq!(parse_money("$-3.10"), Some(-310));
        assert_eq!(parse_money("12.3.4"), None);
        assert_eq!(parse_money("abc"), None);
    }

    #[test]
    fn datetimes() {
        assert_eq!(
            normalize_datetime("2026-12-04T10:30").as_deref(),
            Some("2026-12-04T10:30:00Z")
        );
        assert_eq!(
            normalize_datetime("2026-12-04 10:30:15Z").as_deref(),
            Some("2026-12-04T10:30:15Z")
        );
        assert!(normalize_datetime("2026-12-04T25:00").is_none());
    }
}
