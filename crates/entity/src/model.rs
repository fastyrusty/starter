//! Entity v3 (`urn:smarty-cab:entity:3`) model structures, semantic validation, and canonical fingerprint v3.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::portable::{
    MAX_SAFE_INT, MIN_SAFE_INT, check_portable, digest_json, parse_portable_json,
};
use crate::validate::validate_scalar_value;

/// The Entity v3 schema URI.
pub const SCHEMA_URI: &str = "urn:smarty-cab:entity:3";

/// A validated Entity v3 application model.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub version: i64,
    pub name: String,
    pub collections: Vec<Collection>,
}

/// A single Entity v3 collection (maps 1:1 to a SQL table).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub id_strategy: String,
    #[serde(default)]
    pub timestamps: bool,
    #[serde(default)]
    pub versioned: bool,
    #[serde(default)]
    pub singleton: bool,
    pub fields: Vec<Field>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub indexes: Vec<Index>,
}

/// A single Entity v3 field (maps 1:1 to a SQL column, or a join table for `manyToMany`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub field_type: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub nullable: bool,
    #[serde(default)]
    pub unique: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub precision: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency_field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<EnumOption>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreign_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_delete: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
}

/// An enum option.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnumOption {
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// A collection index declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Index {
    pub fields: Vec<String>,
    #[serde(default)]
    pub unique: bool,
}

/// Loaded and validated Entity v3 model together with its raw JSON and canonical fingerprint.
#[derive(Debug, Clone)]
pub struct LoadedModel {
    pub model: Model,
    pub raw: Value,
    pub fingerprint: String,
}

impl LoadedModel {
    /// Parse, validate, and fingerprint an Entity v3 JSON document.
    pub fn from_json_str(src: &str) -> Result<Self, String> {
        let raw = parse_portable_json(src)?;
        let model: Model =
            serde_json::from_value(raw.clone()).map_err(|e| format!("invalid model JSON: {e}"))?;
        validate_model(&model)?;
        let fingerprint = fingerprint_raw(&raw)?;
        Ok(Self {
            model,
            raw,
            fingerprint,
        })
    }

    /// Look up a collection by logical camelCase name or physical snake_case table name.
    pub fn collection(&self, name: &str) -> Option<&Collection> {
        self.model
            .collections
            .iter()
            .find(|c| c.name == name || snake_case(&c.name) == name)
    }
}

impl Collection {
    /// Physical SQL table name (snake_case).
    pub fn table_name(&self) -> String {
        snake_case(&self.name)
    }

    /// Display title (falls back to `name`).
    pub fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }
}

impl Field {
    /// Wire JSON key name (`foreignKey` for `belongsTo`, otherwise `name`).
    pub fn wire_name(&self) -> &str {
        self.foreign_key.as_deref().unwrap_or(&self.name)
    }

    /// Physical SQL column name (snake_case of `wire_name()`).
    pub fn column_name(&self) -> String {
        snake_case(self.wire_name())
    }

    /// Display title (falls back to `name`).
    pub fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }
}

/// Entity v3 SQL identifier mapping: replace each ASCII uppercase letter with `_<lower>`.
pub fn snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for ch in name.chars() {
        if ch.is_ascii_uppercase() {
            out.push('_');
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_valid_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 40 {
        return false;
    }
    if !bytes[0].is_ascii_lowercase() {
        return false;
    }
    bytes.iter().all(|b| b.is_ascii_alphanumeric())
}

fn reserve(used: &mut HashSet<String>, name: &str) -> Result<(), String> {
    let sql = snake_case(name);
    if !is_valid_name(name) || sql.len() > 63 {
        return Err(format!("invalid or overlong name: {name}"));
    }
    if sql == "oid" || sql == "rowid" {
        return Err(format!("reserved SQL identifier: {name}"));
    }
    let lower = name.to_ascii_lowercase();
    if !used.insert(lower) {
        return Err(format!("name collision: {name}"));
    }
    Ok(())
}

fn check_table_prefix(name: &str) -> Result<(), String> {
    let sql = snake_case(name);
    if sql.starts_with("pg_") || sql.starts_with("sqlite_") || sql.starts_with("entity_idx_") {
        return Err(format!("reserved table prefix: {name}"));
    }
    Ok(())
}

fn is_currency_code(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 3 && b.iter().all(|c| c.is_ascii_uppercase())
}

/// Validate all Entity v3 semantic constraints on a parsed `Model`.
pub fn validate_model(model: &Model) -> Result<(), String> {
    if model.version != 3 {
        return Err(format!("unsupported Entity version: {}", model.version));
    }
    if let Some(uri) = &model.schema
        && uri != SCHEMA_URI
    {
        return Err(format!("unsupported $schema URI: {uri}"));
    }
    if !is_valid_name(&model.name) {
        return Err(format!("invalid model name: {}", model.name));
    }
    if model.collections.is_empty() {
        return Err("model must declare at least one collection".into());
    }

    let mut table_names: HashSet<String> = ["prototype", "constructor"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut targets = HashSet::new();
    for c in &model.collections {
        reserve(&mut table_names, &c.name)?;
        check_table_prefix(&c.name)?;
        if c.id_strategy != "ulid" && c.id_strategy != "integer" {
            return Err(format!("unsupported idStrategy: {}", c.id_strategy));
        }
        targets.insert(c.name.as_str());
    }

    for c in &model.collections {
        let mut used: HashSet<String> = [
            "prototype",
            "constructor",
            "id",
            "version",
            "createdat",
            "updatedat",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();

        let fields_by_name: HashMap<&str, &Field> =
            c.fields.iter().map(|f| (f.name.as_str(), f)).collect();

        for f in &c.fields {
            reserve(&mut used, &f.name)?;
            if f.required && f.default.is_some() {
                return Err(format!(
                    "field {}.{} cannot have both required=true and default",
                    c.name, f.name
                ));
            }
            let t = f.field_type.as_str();
            if let Some(target) = &f.target
                && !targets.contains(target.as_str())
            {
                return Err(format!("unknown target: {target}"));
            }
            match t {
                "ulid" | "string" | "text" | "boolean" | "date" | "datetime" | "timestamp" => {}
                "integer" => {
                    let lo = f.minimum.unwrap_or(MIN_SAFE_INT);
                    let hi = f.maximum.unwrap_or(MAX_SAFE_INT);
                    if lo > hi || lo < MIN_SAFE_INT || hi > MAX_SAFE_INT {
                        return Err(format!("inverted bounds on {}.{}", c.name, f.name));
                    }
                }
                "money" => {
                    let lo = f.minimum.unwrap_or(MIN_SAFE_INT);
                    let hi = f.maximum.unwrap_or(MAX_SAFE_INT);
                    if lo > hi || lo < MIN_SAFE_INT || hi > MAX_SAFE_INT {
                        return Err(format!("inverted bounds on {}.{}", c.name, f.name));
                    }
                    match (&f.currency, &f.currency_field) {
                        (Some(code), None) => {
                            if !is_currency_code(code) {
                                return Err(format!("invalid currency: {code}"));
                            }
                        }
                        (None, Some(cf)) => {
                            let Some(cur_field) = fields_by_name.get(cf.as_str()) else {
                                return Err(format!("unknown currencyField: {cf}"));
                            };
                            let opts = cur_field.options.as_deref().unwrap_or(&[]);
                            if cur_field.field_type != "enum"
                                || cur_field.nullable
                                || (!cur_field.required && cur_field.default.is_none())
                                || opts.is_empty()
                                || !opts.iter().all(|o| is_currency_code(&o.value))
                            {
                                return Err(format!("invalid currencyField: {cf}"));
                            }
                        }
                        _ => {
                            return Err(format!(
                                "money field {}.{} needs exactly one of currency or currencyField",
                                c.name, f.name
                            ));
                        }
                    }
                }
                "decimal" => {
                    let prec = f.precision.ok_or("decimal missing precision")?;
                    let scale = f.scale.ok_or("decimal missing scale")?;
                    if prec < 1 || scale < 0 || scale > prec {
                        return Err(format!(
                            "invalid decimal precision/scale on {}.{}",
                            c.name, f.name
                        ));
                    }
                }
                "enum" => {
                    let opts = f.options.as_deref().ok_or("enum missing options")?;
                    if opts.is_empty() {
                        return Err("enum requires at least one option".into());
                    }
                    let mut seen = HashSet::new();
                    for o in opts {
                        if o.value.contains('\0') || !seen.insert(o.value.as_str()) {
                            return Err("duplicate or invalid enum option".into());
                        }
                    }
                }
                "json" => {
                    if f.unique {
                        return Err("JSON uniqueness is not portable".into());
                    }
                    if let Some(s) = &f.schema {
                        validate_json_subschema(s)?;
                    }
                }
                "belongsTo" => {
                    let fk = f
                        .foreign_key
                        .as_deref()
                        .ok_or("belongsTo missing foreignKey")?;
                    reserve(&mut used, fk)?;
                    let on_delete = f.on_delete.as_deref().ok_or("belongsTo missing onDelete")?;
                    if !matches!(on_delete, "setNull" | "cascade" | "restrict") {
                        return Err(format!("invalid onDelete: {on_delete}"));
                    }
                    if on_delete == "setNull" && !f.nullable {
                        return Err("setNull requires nullable".into());
                    }
                }
                "manyToMany" => {
                    let through = f.through.as_deref().ok_or("manyToMany missing through")?;
                    reserve(&mut table_names, through)?;
                    check_table_prefix(through)?;
                }
                other => return Err(format!("unsupported field type: {other}")),
            }

            if let Some(max_len) = f.max_length {
                let min_len = f.min_length.unwrap_or(0);
                if min_len < 0 || min_len > max_len {
                    return Err(format!("impossible length on {}.{}", c.name, f.name));
                }
            }

            if let Some(default_val) = &f.default {
                check_portable(default_val)?;
                validate_scalar_value(f, default_val)?;
            }
        }

        let mut indexed: HashSet<Vec<String>> = c
            .fields
            .iter()
            .filter(|f| f.unique)
            .map(|f| vec![f.name.clone()])
            .collect();
        for idx in &c.indexes {
            if idx.fields.is_empty() || !indexed.insert(idx.fields.clone()) {
                return Err(format!("duplicate or empty index on {}", c.name));
            }
            for key in &idx.fields {
                let Some(f) = fields_by_name.get(key.as_str()) else {
                    return Err(format!("unknown index field {}.{}", c.name, key));
                };
                if f.field_type == "manyToMany" || f.field_type == "json" {
                    return Err(format!("invalid index field type {}.{}", c.name, key));
                }
            }
        }
    }

    Ok(())
}

/// Allowed JSON schema patterns/formats from `fastygo/entity/v3/json-constraints.json`.
pub const ALLOWED_JSON_FORMATS: &[&str] = &["ipv4"];

fn validate_json_subschema(schema: &Value) -> Result<(), String> {
    const ALLOWED: &[&str] = &[
        "type",
        "items",
        "properties",
        "required",
        "additionalProperties",
        "enum",
        "minItems",
        "maxItems",
        "minLength",
        "maxLength",
        "minimum",
        "maximum",
        "pattern",
        "format",
    ];
    let obj = schema
        .as_object()
        .ok_or("JSON subschema must be an object")?;
    for k in obj.keys() {
        if !ALLOWED.contains(&k.as_str()) {
            return Err(format!("unsupported JSON schema keyword: {k}"));
        }
    }
    if obj.contains_key("minimum") || obj.contains_key("maximum") {
        if obj.get("type").and_then(Value::as_str) != Some("integer") {
            return Err("JSON bounds require type=integer".into());
        }
        let lo = obj
            .get("minimum")
            .and_then(Value::as_i64)
            .unwrap_or(MIN_SAFE_INT);
        let hi = obj
            .get("maximum")
            .and_then(Value::as_i64)
            .unwrap_or(MAX_SAFE_INT);
        if lo > hi {
            return Err("inverted JSON bounds".into());
        }
    }
    if obj.contains_key("pattern") && obj.contains_key("format") {
        return Err("choose at most one of pattern or format".into());
    }
    if let Some(fmt) = obj.get("format") {
        let s = fmt.as_str().ok_or("format must be a string")?;
        if !ALLOWED_JSON_FORMATS.contains(&s) {
            return Err(format!("unsupported JSON format: {s}"));
        }
    }
    if let Some(ap) = obj.get("additionalProperties")
        && !ap.is_boolean()
    {
        return Err("expected boolean additionalProperties".into());
    }
    if let Some(props) = obj.get("properties") {
        let props_obj = props.as_object().ok_or("invalid JSON properties")?;
        for child in props_obj.values() {
            validate_json_subschema(child)?;
        }
    }
    if let Some(items) = obj.get("items") {
        validate_json_subschema(items)?;
    }
    Ok(())
}

/// Compute the canonical Entity v3 fingerprint (`"3:<sha256>"`) from the raw model JSON.
pub fn fingerprint_raw(raw: &Value) -> Result<String, String> {
    let mut doc = raw.clone();
    let root = doc.as_object_mut().ok_or("model must be a JSON object")?;
    root.remove("$schema");

    let collections = root
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .ok_or("model missing collections array")?;

    for c in collections.iter_mut() {
        let c_obj = c.as_object_mut().ok_or("collection must be an object")?;
        c_obj.remove("title");
        for key in ["timestamps", "versioned", "singleton"] {
            if c_obj.get(key).and_then(Value::as_bool) == Some(false) {
                c_obj.remove(key);
            }
        }
        if let Some(Value::Array(idxs)) = c_obj.get_mut("indexes") {
            if idxs.is_empty() {
                c_obj.remove("indexes");
            } else {
                for idx in idxs.iter_mut() {
                    if let Some(idx_obj) = idx.as_object_mut()
                        && idx_obj.get("unique").and_then(Value::as_bool) == Some(false)
                    {
                        idx_obj.remove("unique");
                    }
                }
                idxs.sort_by(|a, b| {
                    let fa = index_fields(a);
                    let fb = index_fields(b);
                    fa.cmp(&fb)
                });
            }
        }
        if let Some(Value::Array(fields)) = c_obj.get_mut("fields") {
            for f in fields.iter_mut() {
                let f_obj = f.as_object_mut().ok_or("field must be an object")?;
                f_obj.remove("title");
                for key in ["required", "nullable", "unique"] {
                    if f_obj.get(key).and_then(Value::as_bool) == Some(false) {
                        f_obj.remove(key);
                    }
                }
                if f_obj.get("minLength").and_then(Value::as_i64) == Some(0) {
                    f_obj.remove("minLength");
                }
                if let Some(Value::Array(opts)) = f_obj.get_mut("options") {
                    for opt in opts.iter_mut() {
                        if let Some(opt_obj) = opt.as_object_mut() {
                            opt_obj.remove("label");
                        }
                    }
                    opts.sort_by(|a, b| {
                        let va = a.get("value").and_then(Value::as_str).unwrap_or("");
                        let vb = b.get("value").and_then(Value::as_str).unwrap_or("");
                        va.cmp(vb)
                    });
                }
            }
            fields.sort_by(|a, b| {
                let na = a.get("name").and_then(Value::as_str).unwrap_or("");
                let nb = b.get("name").and_then(Value::as_str).unwrap_or("");
                na.cmp(nb)
            });
        }
    }

    collections.sort_by(|a, b| {
        let na = a.get("name").and_then(Value::as_str).unwrap_or("");
        let nb = b.get("name").and_then(Value::as_str).unwrap_or("");
        na.cmp(nb)
    });

    Ok(format!("3:{}", digest_json(&doc)?))
}

fn index_fields(v: &Value) -> Vec<String> {
    v.get("fields")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
