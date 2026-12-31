//! Small HTTP helpers for query strings, URL-encoded forms, and JSON bodies.

use std::collections::HashMap;

use laravel::http::Request;
use serde_json::{Map, Value};

pub fn query_map(req: &Request) -> HashMap<String, String> {
    parse_pairs(req.uri().query().unwrap_or(""))
}

pub fn json_body(req: &Request) -> Result<Value, String> {
    let val = req
        .json::<Value>()
        .map_err(|e| format!("invalid JSON body: {e}"))?;
    entity::check_portable(&val)?;
    Ok(val)
}

pub fn form_map(req: &Request) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for (k, v) in req.parse::<Map<String, Value>>().unwrap_or_default() {
        let s = match v {
            Value::String(s) => s,
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => {
                if b {
                    "true".to_owned()
                } else {
                    "false".to_owned()
                }
            }
            Value::Null => String::new(),
            other => other.to_string(),
        };
        map.insert(k, s);
    }
    map
}

pub fn json_object_body(req: &Request) -> Result<Map<String, Value>, String> {
    match json_body(req)? {
        Value::Object(m) => Ok(m),
        _ => Err("expected JSON object body".to_owned()),
    }
}

fn parse_pairs(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(urldecode(k), urldecode(v));
    }
    map
}

fn urldecode(text: &str) -> String {
    let bytes = text.replace('+', " ").into_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}
