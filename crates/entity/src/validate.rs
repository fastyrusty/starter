//! Typed Entity v3 value & record validation (all 13 field types + closed JSON subschemas).

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::model::{Collection, Field, Model};
use crate::portable::{MAX_SAFE_INT, MIN_SAFE_INT, canonical_json, check_portable};

/// Write mode for record validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteMode {
    Create,
    Patch,
}

/// Validated scalar columns + `manyToMany` join assignments ready for SQL execution.
#[derive(Debug, Clone)]
pub struct ValidatedWrite {
    /// Column name (snake_case) -> SQL-ready JSON value (booleans as 0/1, json as canonical string).
    pub columns: Vec<(String, Value)>,
    /// Join table (snake_case) -> list of target IDs.
    pub joins: Vec<(String, Vec<Value>)>,
}

/// Validate a single scalar or JSON field value and return its SQL-ready representation.
pub fn validate_scalar_value(field: &Field, v: &Value) -> Result<Value, String> {
    check_portable(v)?;
    if v.is_null() {
        if field.nullable {
            return Ok(Value::Null);
        }
        return Err(format!("field '{}' cannot be null", field.wire_name()));
    }
    match field.field_type.as_str() {
        "ulid" => {
            let s = v.as_str().ok_or("expected ULID string")?;
            if !is_valid_ulid(s) {
                return Err(format!("invalid ULID for '{}'", field.wire_name()));
            }
            Ok(Value::String(s.to_owned()))
        }
        "boolean" => {
            let b = v.as_bool().ok_or("expected boolean")?;
            Ok(Value::from(i64::from(b)))
        }
        "integer" | "money" => {
            let i = v.as_i64().ok_or("expected safe integer")?;
            let lo = field.minimum.unwrap_or(MIN_SAFE_INT);
            let hi = field.maximum.unwrap_or(MAX_SAFE_INT);
            if i < lo || i > hi {
                return Err(format!(
                    "field '{}' value {i} outside [{lo}, {hi}]",
                    field.wire_name()
                ));
            }
            Ok(Value::from(i))
        }
        "string" | "text" => {
            let s = v.as_str().ok_or("expected string")?;
            if s.contains('\0') {
                return Err("string cannot contain NUL".into());
            }
            let len = s.chars().count() as i64;
            let min_len = field.min_length.unwrap_or(0);
            if len < min_len {
                return Err(format!(
                    "field '{}' shorter than minLength {min_len}",
                    field.wire_name()
                ));
            }
            if let Some(max_len) = field.max_length
                && len > max_len
            {
                return Err(format!(
                    "field '{}' longer than maxLength {max_len}",
                    field.wire_name()
                ));
            }
            Ok(Value::String(s.to_owned()))
        }
        "enum" => {
            let s = v.as_str().ok_or("expected enum string")?;
            let opts = field.options.as_deref().unwrap_or(&[]);
            if !opts.iter().any(|o| o.value == s) {
                return Err(format!(
                    "unknown enum option '{s}' for '{}'",
                    field.wire_name()
                ));
            }
            Ok(Value::String(s.to_owned()))
        }
        "decimal" => {
            let s = v.as_str().ok_or("expected decimal string")?;
            let prec = field.precision.unwrap_or(18) as usize;
            let scale = field.scale.unwrap_or(0) as usize;
            validate_decimal(s, prec, scale)?;
            Ok(Value::String(s.to_owned()))
        }
        "date" => {
            let s = v.as_str().ok_or("expected date string")?;
            if !is_valid_date(s) {
                return Err(format!("invalid date '{s}' for '{}'", field.wire_name()));
            }
            Ok(Value::String(s.to_owned()))
        }
        "datetime" => {
            let s = v.as_str().ok_or("expected datetime string")?;
            if !is_valid_datetime(s) {
                return Err(format!(
                    "invalid datetime '{s}' for '{}'",
                    field.wire_name()
                ));
            }
            Ok(Value::String(s.to_owned()))
        }
        "timestamp" => {
            let s = v.as_str().ok_or("expected timestamp string")?;
            if !is_valid_timestamp(s) {
                return Err(format!(
                    "invalid timestamp '{s}' for '{}'",
                    field.wire_name()
                ));
            }
            Ok(Value::String(s.to_owned()))
        }
        "json" => {
            if let Some(schema) = &field.schema {
                validate_json_value(schema, v)?;
            }
            Ok(Value::String(canonical_json(v)?))
        }
        other => Err(format!("unsupported scalar type: {other}")),
    }
}

/// Validate a full create or partial patch payload against `collection`.
pub fn validate_record(
    model: &Model,
    collection: &Collection,
    input: &Map<String, Value>,
    mode: WriteMode,
) -> Result<ValidatedWrite, String> {
    let strategies: HashMap<&str, &str> = model
        .collections
        .iter()
        .map(|c| (c.name.as_str(), c.id_strategy.as_str()))
        .collect();

    let mut pending: HashMap<&str, &Value> = input.iter().map(|(k, v)| (k.as_str(), v)).collect();
    let mut columns = Vec::new();
    let mut joins = Vec::new();

    for f in &collection.fields {
        let wire = f.wire_name();
        let col_name = f.column_name();
        // Accept either camelCase wire name or snake_case column name for convenience.
        let provided = pending
            .remove(wire)
            .or_else(|| pending.remove(col_name.as_str()));

        let val = match provided {
            Some(v) => v.clone(),
            None if mode == WriteMode::Patch => continue,
            None if f.required => return Err(format!("missing required field: {wire}")),
            None => {
                if let Some(def) = &f.default {
                    def.clone()
                } else if f.field_type == "manyToMany" {
                    Value::Array(Vec::new())
                } else if f.nullable {
                    Value::Null
                } else {
                    return Err(format!("missing field without default: {wire}"));
                }
            }
        };

        match f.field_type.as_str() {
            "manyToMany" => {
                let arr = val
                    .as_array()
                    .ok_or_else(|| format!("expected array for '{wire}'"))?;
                let target = f.target.as_deref().ok_or("manyToMany missing target")?;
                let strat = strategies.get(target).copied().unwrap_or("ulid");
                let mut seen = HashSet::new();
                let mut ids = Vec::with_capacity(arr.len());
                for item in arr {
                    validate_id(strat, item)?;
                    let key = item.to_string();
                    if !seen.insert(key) {
                        return Err(format!("duplicate ID in '{wire}'"));
                    }
                    ids.push(item.clone());
                }
                let through = crate::model::snake_case(
                    f.through.as_deref().ok_or("manyToMany missing through")?,
                );
                joins.push((through, ids));
            }
            "belongsTo" => {
                if val.is_null() {
                    if !f.nullable {
                        return Err(format!("field '{wire}' cannot be null"));
                    }
                    columns.push((col_name, Value::Null));
                } else {
                    let target = f.target.as_deref().ok_or("belongsTo missing target")?;
                    let strat = strategies.get(target).copied().unwrap_or("ulid");
                    validate_id(strat, &val)?;
                    columns.push((col_name, val));
                }
            }
            _ => {
                let sql_val = validate_scalar_value(f, &val)?;
                columns.push((col_name, sql_val));
            }
        }
    }

    if !pending.is_empty() {
        let extras: Vec<&str> = pending.keys().copied().collect();
        return Err(format!("unknown or system fields: {}", extras.join(", ")));
    }

    Ok(ValidatedWrite { columns, joins })
}

pub fn validate_id(strategy: &str, v: &Value) -> Result<(), String> {
    check_portable(v)?;
    if strategy == "integer" {
        let i = v.as_i64().ok_or("expected positive integer ID")?;
        if i <= 0 || i > MAX_SAFE_INT {
            return Err("expected positive integer ID".into());
        }
        Ok(())
    } else {
        let s = v.as_str().ok_or("expected ULID string ID")?;
        if !is_valid_ulid(s) {
            return Err(format!("invalid ULID: {s}"));
        }
        Ok(())
    }
}

/// Crockford Base32 ULID check: `[0-7][0-9A-HJKMNP-TV-Z]{25}`.
pub fn is_valid_ulid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 26 || !(b'0'..=b'7').contains(&b[0]) {
        return false;
    }
    b[1..].iter().all(|c| {
        matches!(
            c,
            b'0'..=b'9' | b'A'..=b'H' | b'J'..=b'K' | b'M'..=b'N' | b'P'..=b'T' | b'V'..=b'Z'
        )
    })
}

fn validate_decimal(s: &str, precision: usize, scale: usize) -> Result<(), String> {
    if s.is_empty() || s.contains('\0') {
        return Err("empty decimal".into());
    }
    let (neg, body) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let (whole, frac) = match body.split_once('.') {
        Some((w, f)) => {
            if scale == 0 {
                return Err("decimal with scale=0 cannot have fractional part".into());
            }
            (w, Some(f))
        }
        None => {
            if scale > 0 {
                return Err(format!("decimal requires {scale} fractional digits"));
            }
            (body, None)
        }
    };
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return Err("invalid decimal integer part".into());
    }
    if whole.len() > 1 && whole.starts_with('0') {
        return Err("extra leading zero in decimal".into());
    }
    if let Some(f) = frac
        && (f.len() != scale || !f.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("invalid decimal fractional part".into());
    }
    let sig_whole = whole.trim_start_matches('0');
    if sig_whole.len() > precision - scale {
        return Err("decimal overflow".into());
    }
    if neg && sig_whole.is_empty() && frac.is_none_or(|f| f.bytes().all(|b| b == b'0')) {
        return Err("negative zero decimal".into());
    }
    Ok(())
}

fn is_leap_year(y: u32) -> bool {
    (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400)
}

fn parse_u32(s: &str) -> Option<u32> {
    if s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

pub fn is_valid_date(s: &str) -> bool {
    if s.len() != 10 {
        return false;
    }
    let b = s.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let (Some(y), Some(m), Some(d)) = (
        parse_u32(&s[0..4]),
        parse_u32(&s[5..7]),
        parse_u32(&s[8..10]),
    ) else {
        return false;
    };
    if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || d == 0 {
        return false;
    }
    let max_d = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    };
    d <= max_d
}

pub fn is_valid_datetime(s: &str) -> bool {
    if s.len() != 16 {
        return false;
    }
    let b = s.as_bytes();
    if b[10] != b'T' || b[13] != b':' {
        return false;
    }
    if !is_valid_date(&s[0..10]) {
        return false;
    }
    let (Some(h), Some(min)) = (parse_u32(&s[11..13]), parse_u32(&s[14..16])) else {
        return false;
    };
    h <= 23 && min <= 59
}

pub fn is_valid_timestamp(s: &str) -> bool {
    if s.len() != 20 {
        return false;
    }
    let b = s.as_bytes();
    if b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'Z' {
        return false;
    }
    if !is_valid_datetime(&s[0..16]) {
        return false;
    }
    parse_u32(&s[17..19]).is_some_and(|sec| sec <= 59)
}

fn is_valid_ipv4(s: &str) -> bool {
    if s.contains('\r') || s.contains('\n') {
        return false;
    }
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    parts.into_iter().all(|p| {
        if p.is_empty() || (p.len() > 1 && p.starts_with('0')) {
            return false;
        }
        p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n <= 255)
    })
}

/// Validate a JSON value against a closed Entity v3 inline JSON subschema.
pub fn validate_json_value(schema: &Value, v: &Value) -> Result<(), String> {
    let Some(obj) = schema.as_object() else {
        return Ok(());
    };
    if let Some(enum_vals) = obj.get("enum").and_then(Value::as_array)
        && !enum_vals.iter().any(|allowed| allowed == v)
    {
        return Err("JSON value not in enum".into());
    }
    if let Some(ty) = obj.get("type").and_then(Value::as_str) {
        let ok = match ty {
            "object" => v.is_object(),
            "array" => v.is_array(),
            "string" => v.is_string(),
            "integer" => v.as_i64().is_some(),
            "boolean" => v.is_boolean(),
            "null" => v.is_null(),
            _ => false,
        };
        if !ok {
            return Err(format!("JSON value does not match type '{ty}'"));
        }
    }
    if let Some(s) = v.as_str() {
        let len = s.chars().count() as i64;
        if let Some(min_l) = obj.get("minLength").and_then(Value::as_i64)
            && len < min_l
        {
            return Err("JSON string shorter than minLength".into());
        }
        if let Some(max_l) = obj.get("maxLength").and_then(Value::as_i64)
            && len > max_l
        {
            return Err("JSON string longer than maxLength".into());
        }
        if obj.get("format").and_then(Value::as_str) == Some("ipv4") && !is_valid_ipv4(s) {
            return Err("invalid ipv4 in JSON string".into());
        }
    }
    if let Some(i) = v.as_i64() {
        if let Some(min_v) = obj.get("minimum").and_then(Value::as_i64)
            && i < min_v
        {
            return Err("JSON integer below minimum".into());
        }
        if let Some(max_v) = obj.get("maximum").and_then(Value::as_i64)
            && i > max_v
        {
            return Err("JSON integer above maximum".into());
        }
    }
    if let Some(arr) = v.as_array() {
        if let Some(min_i) = obj.get("minItems").and_then(Value::as_u64)
            && (arr.len() as u64) < min_i
        {
            return Err("JSON array shorter than minItems".into());
        }
        if let Some(max_i) = obj.get("maxItems").and_then(Value::as_u64)
            && (arr.len() as u64) > max_i
        {
            return Err("JSON array longer than maxItems".into());
        }
        if let Some(item_schema) = obj.get("items") {
            for item in arr {
                validate_json_value(item_schema, item)?;
            }
        }
    }
    if let Some(map) = v.as_object() {
        if let Some(req) = obj.get("required").and_then(Value::as_array) {
            for key in req.iter().filter_map(Value::as_str) {
                if !map.contains_key(key) {
                    return Err(format!("missing required JSON property '{key}'"));
                }
            }
        }
        let props = obj.get("properties").and_then(Value::as_object);
        let allow_extra = obj
            .get("additionalProperties")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        for (k, val) in map {
            if let Some(child_schema) = props.and_then(|p| p.get(k)) {
                validate_json_value(child_schema, val)?;
            } else if !allow_extra {
                return Err(format!("unexpected JSON property '{k}'"));
            }
        }
    }
    Ok(())
}
