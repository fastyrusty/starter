//! Portable JSON v3 boundary, canonical UTF-8 JSON serialization, and SHA-256 digest.
//!
//! Follows `smarty-cab/entity` `v3/README.md` and `v3/changeset.md`:
//! - Rejects duplicate object keys, negative zero (`-0`), floats/exponents, and integers outside
//!   the IEEE-754 safe integer range `[-9007199254740991, 9007199254740991]`.
//! - Serializes compact UTF-8 JSON with all object keys sorted recursively in Unicode scalar
//!   (lexicographic UTF-8 byte) order and standard JSON string escapes.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};

/// Maximum portable safe integer: 2^53 - 1.
pub const MAX_SAFE_INT: i64 = 9_007_199_254_740_991;
/// Minimum portable safe integer: -(2^53 - 1).
pub const MIN_SAFE_INT: i64 = -MAX_SAFE_INT;

/// Strict portable JSON parser that rejects duplicate keys, `-0`, floats, exponents,
/// and integers outside `[MIN_SAFE_INT, MAX_SAFE_INT]`.
pub fn parse_portable_json(input: &str) -> Result<Value, String> {
    let mut parser = Parser::new(input);
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err("trailing characters after JSON value".into());
    }
    Ok(value)
}

/// Verify an already-parsed `serde_json::Value` conforms to the portable JSON v3 subset.
pub fn check_portable(value: &Value) -> Result<(), String> {
    match value {
        Value::Null | Value::Bool(_) | Value::String(_) => Ok(()),
        Value::Number(n) => {
            if n.is_f64() && !n.is_i64() && !n.is_u64() {
                return Err("expected safe JSON integer literal".into());
            }
            let Some(i) = n.as_i64() else {
                return Err("expected safe JSON integer literal".into());
            };
            if !(MIN_SAFE_INT..=MAX_SAFE_INT).contains(&i) {
                return Err("integer outside portable safe range".into());
            }
            Ok(())
        }
        Value::Array(items) => {
            for item in items {
                check_portable(item)?;
            }
            Ok(())
        }
        Value::Object(map) => {
            for v in map.values() {
                check_portable(v)?;
            }
            Ok(())
        }
    }
}

/// Serialize a portable JSON value to canonical compact UTF-8 bytes (recursively sorted keys).
pub fn canonical_json(value: &Value) -> Result<String, String> {
    check_portable(value)?;
    let mut out = String::new();
    write_canonical(value, &mut out)?;
    Ok(out)
}

/// Lowercase hex SHA-256 of canonical UTF-8 JSON bytes.
pub fn digest_json(value: &Value) -> Result<String, String> {
    let bytes = canonical_json(value)?;
    let hash = Sha256::digest(bytes.as_bytes());
    let mut hex = String::with_capacity(64);
    for b in hash {
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

fn write_canonical(value: &Value, out: &mut String) -> Result<(), String> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            let i = n
                .as_i64()
                .ok_or_else(|| "expected safe JSON integer literal".to_owned())?;
            let _ = write!(out, "{i}");
        }
        Value::String(s) => write_json_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_canonical(item, out)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            // Rust `str::cmp` compares UTF-8 bytes, which is identical to Unicode scalar order.
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.as_str().cmp(b.as_str()));
            for (idx, (k, v)) in entries.into_iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_json_string(k, out);
                out.push(':');
                write_canonical(v, out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{000C}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(Value::String),
            Some(b't') => self.expect_lit(b"true", Value::Bool(true)),
            Some(b'f') => self.expect_lit(b"false", Value::Bool(false)),
            Some(b'n') => self.expect_lit(b"null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_integer(),
            Some(c) => Err(format!("unexpected byte '{}' at {}", c as char, self.pos)),
            None => Err("unexpected end of JSON input".into()),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], val: Value) -> Result<Value, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid literal at {}", self.pos))
        }
    }

    fn parse_object(&mut self) -> Result<Value, String> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut map = Map::new();
        let mut seen = BTreeSet::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Value::Object(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(format!("expected object key at {}", self.pos));
            }
            let key = self.parse_string()?;
            if !seen.insert(key.clone()) {
                return Err(format!("duplicate key: {key}"));
            }
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Object(map));
                }
                _ => return Err(format!("expected ',' or '}}' at {}", self.pos)),
            }
        }
    }

    fn parse_array(&mut self) -> Result<Value, String> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(format!("expected ',' or ']' at {}", self.pos)),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        let start = self.pos;
        self.pos += 1; // opening '"'
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'"' => {
                    self.pos += 1;
                    let raw = &self.src[start..self.pos];
                    return serde_json::from_str::<String>(raw)
                        .map_err(|e| format!("invalid string: {e}"));
                }
                b'\\' => {
                    self.pos += 2;
                }
                b if b < 0x20 => return Err(format!("unescaped control char at {}", self.pos)),
                _ => self.pos += 1,
            }
        }
        Err("unterminated string".into())
    }

    fn parse_integer(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err("leading zero in integer".into());
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(format!("invalid number at {}", self.pos)),
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err("expected safe JSON integer literal".into());
        }
        let raw = &self.src[start..self.pos];
        if raw == "-0" {
            return Err("negative zero".into());
        }
        let parsed = raw
            .parse::<i64>()
            .map_err(|_| "integer outside portable safe range".to_owned())?;
        if !(MIN_SAFE_INT..=MAX_SAFE_INT).contains(&parsed) {
            return Err("integer outside portable safe range".into());
        }
        Ok(Value::Number(Number::from(parsed)))
    }
}
