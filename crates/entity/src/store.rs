//! Async Entity v3 runtime store: DDL migration, `bind()` + schema drift check, and generic CRUD.

use std::collections::{BTreeMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use laravel::db::{self, AssertSqlSafe, FromRow, Row as DbRow, Transaction, Values, col};
use serde::Serialize;
use serde_json::{Map, Value};
use ulid::Ulid;

use crate::ddl::{Engine, entity_meta_ddl, project};
use crate::model::{Collection, LoadedModel, snake_case};
use crate::portable::canonical_json;
use crate::validate::{WriteMode, validate_record};

/// A decoded SQL row as a JSON object (column_name -> Value).
#[derive(Debug, Clone, Default)]
pub struct DynamicRow(pub Map<String, Value>);

impl FromRow for DynamicRow {
    fn from_row(row: &DbRow) -> laravel::Result<Self> {
        let mut map = Map::new();
        let names: Vec<String> = row.column_names().into_iter().map(str::to_owned).collect();
        for (index, name) in names.into_iter().enumerate() {
            let value = if let Ok(v) = row.try_get::<Option<i64>>(index) {
                v.map(Value::from).unwrap_or(Value::Null)
            } else if let Ok(v) = row.try_get::<Option<i32>>(index) {
                v.map(|n| Value::from(i64::from(n))).unwrap_or(Value::Null)
            } else if let Ok(v) = row.try_get::<Option<i16>>(index) {
                v.map(|n| Value::from(i64::from(n))).unwrap_or(Value::Null)
            } else if let Ok(v) = row.try_get::<Option<String>>(index) {
                v.map(Value::String).unwrap_or(Value::Null)
            } else {
                Value::Null
            };
            map.insert(name, value);
        }
        Ok(Self(map))
    }
}

/// Result of `bind()` + live schema drift inspection.
#[derive(Debug, Clone, Serialize)]
pub struct BindReport {
    pub ok: bool,
    pub engine: String,
    pub model_name: String,
    pub version: i64,
    pub fingerprint: String,
    pub stored_fingerprint: Option<String>,
    pub missing_tables: Vec<String>,
    pub missing_columns: BTreeMap<String, Vec<String>>,
    pub drift_reasons: Vec<String>,
}

/// Query parameters for listing collection records.
#[derive(Debug, Clone, Default)]
pub struct ListParams {
    pub limit: u64,
    pub offset: u64,
    pub status: Option<String>,
    pub search: Option<String>,
    pub filters: Vec<(String, String)>,
    pub order_by: Option<(String, bool)>,
}

/// Paginated list result.
#[derive(Debug, Clone, Serialize)]
pub struct ListResult {
    pub collection: String,
    pub total: u64,
    pub limit: u64,
    pub offset: u64,
    pub items: Vec<Map<String, Value>>,
}

/// Generate a new uppercase Crockford Base32 ULID string.
pub fn new_ulid() -> String {
    Ulid::new().to_string()
}

/// Current UTC timestamp in Entity v3 canonical format: `YYYY-MM-DDTHH:MM:SSZ`.
pub fn now_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_utc(secs)
}

fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Detect the active database engine on the default connection.
pub fn active_engine() -> laravel::Result<Engine> {
    let conn = db::default_connection()?;
    Ok(engine_from_name(conn.driver_name()))
}

fn engine_from_name(name: &str) -> Engine {
    if name.eq_ignore_ascii_case("postgres") || name.eq_ignore_ascii_case("postgresql") {
        Engine::Postgres
    } else {
        Engine::Sqlite
    }
}

/// Apply the full Entity v3 DDL and record `_entity_meta` inside a migration transaction.
pub async fn migrate_in_tx(tx: &mut Transaction<'_>, loaded: &LoadedModel) -> laravel::Result<()> {
    let engine = match format!("{:?}", tx.driver()).to_ascii_lowercase().as_str() {
        s if s.contains("postgres") => Engine::Postgres,
        _ => Engine::Sqlite,
    };
    let proj = project(&loaded.model, engine)
        .map_err(|e| laravel::Error::msg(format!("entity DDL projection failed: {e}")))?;

    if engine == Engine::Sqlite {
        tx.query(AssertSqlSafe("PRAGMA foreign_keys = ON;".to_owned()))
            .statement()
            .await?;
    }

    for stmt in proj.statements() {
        tx.query(AssertSqlSafe(stmt)).statement().await?;
    }

    tx.query(AssertSqlSafe(entity_meta_ddl(engine).to_owned()))
        .statement()
        .await?;

    let model_json = canonical_json(&loaded.raw)
        .map_err(|e| laravel::Error::msg(format!("canonical model JSON failed: {e}")))?;
    let applied_at = now_utc();

    // Upsert singleton row id = 1 in _entity_meta.
    tx.query(AssertSqlSafe(
        "DELETE FROM \"_entity_meta\" WHERE id = 1".to_owned(),
    ))
    .statement()
    .await?;

    let insert_sql = if engine == Engine::Postgres {
        "INSERT INTO \"_entity_meta\" (id, model_name, version, fingerprint, model_json, applied_at) VALUES (1, $1, $2, $3, $4, $5)"
    } else {
        "INSERT INTO \"_entity_meta\" (id, model_name, version, fingerprint, model_json, applied_at) VALUES (1, ?, ?, ?, ?, ?)"
    };
    tx.query(AssertSqlSafe(insert_sql.to_owned()))
        .bind(loaded.model.name.clone())
        .bind(loaded.model.version)
        .bind(loaded.fingerprint.clone())
        .bind(model_json)
        .bind(applied_at)
        .statement()
        .await?;

    Ok(())
}

/// Bind the loaded Entity v3 model to the live database and verify there is no schema drift.
pub async fn bind(loaded: &LoadedModel) -> laravel::Result<BindReport> {
    let conn = db::default_connection()?;
    let engine = engine_from_name(conn.driver_name());
    let mut drift_reasons = Vec::new();
    let mut missing_tables = Vec::new();
    let mut missing_columns: BTreeMap<String, Vec<String>> = BTreeMap::new();

    // 1. Read _entity_meta fingerprint.
    let stored_fingerprint = match conn
        .query(AssertSqlSafe(
            "SELECT fingerprint FROM \"_entity_meta\" WHERE id = 1".to_owned(),
        ))
        .select_one_as::<DynamicRow>()
        .await
    {
        Ok(Some(row)) => row
            .0
            .get("fingerprint")
            .and_then(Value::as_str)
            .map(str::to_owned),
        Ok(None) => {
            drift_reasons.push("_entity_meta row id=1 is missing".to_owned());
            None
        }
        Err(_) => {
            drift_reasons.push("_entity_meta table is missing".to_owned());
            None
        }
    };

    if let Some(ref stored) = stored_fingerprint
        && stored != &loaded.fingerprint
    {
        drift_reasons.push(format!(
            "fingerprint mismatch: db has {stored}, model expects {}",
            loaded.fingerprint
        ));
    }

    // 2. Introspect live tables and columns.
    let live_tables = list_live_tables(&conn, engine).await?;

    for c in &loaded.model.collections {
        let table = c.table_name();
        if !live_tables.contains(&table) {
            missing_tables.push(table.clone());
            drift_reasons.push(format!("missing table '{table}'"));
            continue;
        }
        let live_cols = list_live_columns(&conn, engine, &table).await?;
        let mut expected_cols = vec!["id".to_owned()];
        for f in &c.fields {
            if f.field_type == "manyToMany" {
                if let Some(through) = &f.through {
                    let join_table = snake_case(through);
                    if !live_tables.contains(&join_table) {
                        missing_tables.push(join_table.clone());
                        drift_reasons.push(format!("missing join table '{join_table}'"));
                    }
                }
                continue;
            }
            expected_cols.push(f.column_name());
        }
        if c.timestamps {
            expected_cols.push("created_at".to_owned());
            expected_cols.push("updated_at".to_owned());
        }
        if c.versioned {
            expected_cols.push("version".to_owned());
        }

        let missing: Vec<String> = expected_cols
            .into_iter()
            .filter(|col_name| !live_cols.contains(col_name))
            .collect();
        if !missing.is_empty() {
            drift_reasons.push(format!(
                "table '{table}' missing columns: {}",
                missing.join(", ")
            ));
            missing_columns.insert(table, missing);
        }
    }

    Ok(BindReport {
        ok: drift_reasons.is_empty(),
        engine: engine.as_str().to_owned(),
        model_name: loaded.model.name.clone(),
        version: loaded.model.version,
        fingerprint: loaded.fingerprint.clone(),
        stored_fingerprint,
        missing_tables,
        missing_columns,
        drift_reasons,
    })
}

async fn list_live_tables(
    conn: &db::Connection,
    engine: Engine,
) -> laravel::Result<HashSet<String>> {
    let sql = match engine {
        Engine::Sqlite => "SELECT name FROM sqlite_master WHERE type = 'table'",
        Engine::Postgres => {
            "SELECT table_name AS name FROM information_schema.tables WHERE table_schema = current_schema()"
        }
    };
    let rows: Vec<DynamicRow> = conn
        .query(AssertSqlSafe(sql.to_owned()))
        .select_as()
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| r.0.get("name").and_then(Value::as_str).map(str::to_owned))
        .collect())
}

async fn list_live_columns(
    conn: &db::Connection,
    engine: Engine,
    table: &str,
) -> laravel::Result<HashSet<String>> {
    let rows: Vec<DynamicRow> = match engine {
        Engine::Sqlite => {
            let sql = format!("PRAGMA table_info(\"{table}\")");
            conn.query(AssertSqlSafe(sql)).select_as().await?
        }
        Engine::Postgres => {
            conn.query(AssertSqlSafe(
                "SELECT column_name AS name FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = $1"
                    .to_owned(),
            ))
            .bind(table.to_owned())
            .select_as()
            .await?
        }
    };
    Ok(rows
        .into_iter()
        .filter_map(|r| r.0.get("name").and_then(Value::as_str).map(str::to_owned))
        .collect())
}

fn push_value(values: Values, column: &str, v: &Value) -> Values {
    match v {
        Value::Null => values.set(column, None::<String>),
        Value::Bool(b) => values.set(column, i64::from(*b)),
        Value::Number(n) => values.set(column, n.as_i64().unwrap_or(0)),
        Value::String(s) => values.set(column, s.clone()),
        other => values.set(column, other.to_string()),
    }
}

/// Convert a physical SQL row (snake_case columns, 0/1 booleans, JSON strings) into Entity v3 wire JSON.
pub fn to_wire_record(
    collection: &Collection,
    row: &Map<String, Value>,
    joins: &BTreeMap<String, Vec<Value>>,
) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(id) = row.get("id") {
        out.insert("id".to_owned(), id.clone());
    }
    for f in &collection.fields {
        let wire = f.wire_name().to_owned();
        if f.field_type == "manyToMany" {
            let ids = joins.get(&wire).cloned().unwrap_or_default();
            out.insert(wire, Value::Array(ids));
            continue;
        }
        let col_name = f.column_name();
        let raw = row.get(&col_name).cloned().unwrap_or(Value::Null);
        let decoded = match (f.field_type.as_str(), raw) {
            (_, Value::Null) => Value::Null,
            ("boolean", Value::Number(n)) => Value::Bool(n.as_i64().unwrap_or(0) != 0),
            ("boolean", Value::Bool(b)) => Value::Bool(b),
            ("json", Value::String(s)) => serde_json::from_str(&s).unwrap_or(Value::String(s)),
            (_, v) => v,
        };
        out.insert(wire, decoded);
    }
    if collection.timestamps {
        if let Some(v) = row.get("created_at") {
            out.insert("createdAt".to_owned(), v.clone());
        }
        if let Some(v) = row.get("updated_at") {
            out.insert("updatedAt".to_owned(), v.clone());
        }
    }
    if collection.versioned
        && let Some(v) = row.get("version")
    {
        out.insert("version".to_owned(), v.clone());
    }
    out
}

async fn load_joins_for(
    collection: &Collection,
    source_id: &str,
) -> laravel::Result<BTreeMap<String, Vec<Value>>> {
    let mut out = BTreeMap::new();
    for f in &collection.fields {
        if f.field_type != "manyToMany" {
            continue;
        }
        let Some(through) = &f.through else {
            continue;
        };
        let rows: Vec<DynamicRow> = db::table(snake_case(through))
            .select(["target_id"])
            .filter(col("source_id").eq(source_id.to_owned()))
            .order_by("target_id")
            .get()
            .await?;
        let ids: Vec<Value> = rows
            .into_iter()
            .filter_map(|r| r.0.get("target_id").cloned())
            .collect();
        out.insert(f.wire_name().to_owned(), ids);
    }
    Ok(out)
}

/// Count rows in a collection table.
pub async fn count(collection: &Collection) -> laravel::Result<u64> {
    db::table(collection.table_name()).count().await
}

/// List records of `collection` with optional filtering, search, sorting, and pagination.
pub async fn list(collection: &Collection, params: &ListParams) -> laravel::Result<ListResult> {
    let table = collection.table_name();
    let limit = if params.limit == 0 {
        50
    } else {
        params.limit.min(200)
    };
    let mut q = db::table(table.as_str());
    if let Some(ref status) = params.status
        && collection
            .fields
            .iter()
            .any(|f| f.column_name() == "status")
    {
        q = q.filter(col("status").eq(status.clone()));
    }
    for (col_name, val) in &params.filters {
        if collection
            .fields
            .iter()
            .any(|f| f.column_name() == *col_name || f.wire_name() == col_name)
        {
            let phys = collection
                .fields
                .iter()
                .find(|f| f.column_name() == *col_name || f.wire_name() == col_name)
                .map_or_else(|| col_name.clone(), crate::model::Field::column_name);
            q = q.filter(col(&phys).eq(val.clone()));
        }
    }
    let all_rows: Vec<DynamicRow> = if let Some((ref sort_col, desc)) = params.order_by {
        if desc {
            q.order_by(col(sort_col).desc()).get().await?
        } else {
            q.order_by(sort_col.as_str()).get().await?
        }
    } else if collection.timestamps {
        q.order_by(col("created_at").desc()).get().await?
    } else {
        q.order_by("id").get().await?
    };

    let needle = params
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let filtered: Vec<DynamicRow> = match needle {
        Some(ref n) => all_rows
            .into_iter()
            .filter(|row| {
                row.0.values().any(|v| match v {
                    Value::String(s) => s.to_lowercase().contains(n),
                    Value::Number(num) => num.to_string().contains(n),
                    _ => false,
                })
            })
            .collect(),
        None => all_rows,
    };

    let total = filtered.len() as u64;
    let slice = filtered
        .into_iter()
        .skip(params.offset as usize)
        .take(limit as usize);

    let mut items = Vec::new();
    for row in slice {
        let id_str = row
            .0
            .get("id")
            .and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| Some(v.to_string()))
            })
            .unwrap_or_default();
        let joins = load_joins_for(collection, &id_str).await?;
        items.push(to_wire_record(collection, &row.0, &joins));
    }

    Ok(ListResult {
        collection: collection.name.clone(),
        total,
        limit,
        offset: params.offset,
        items,
    })
}

/// Get a single record by ID.
pub async fn get(collection: &Collection, id: &str) -> laravel::Result<Option<Map<String, Value>>> {
    let row: Option<DynamicRow> = db::table(collection.table_name())
        .filter(col("id").eq(id.to_owned()))
        .first()
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let joins = load_joins_for(collection, id).await?;
    Ok(Some(to_wire_record(collection, &row.0, &joins)))
}

/// Get the first record matching a column value (e.g., `slug`).
pub async fn find_by(
    collection: &Collection,
    column: &str,
    value: &str,
) -> laravel::Result<Option<Map<String, Value>>> {
    let row: Option<DynamicRow> = db::table(collection.table_name())
        .filter(col(column).eq(value.to_owned()))
        .first()
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let id = row
        .0
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let joins = load_joins_for(collection, &id).await?;
    Ok(Some(to_wire_record(collection, &row.0, &joins)))
}

/// Get the singleton record (e.g. `siteSettings`), if present.
pub async fn get_singleton(collection: &Collection) -> laravel::Result<Option<Map<String, Value>>> {
    let row: Option<DynamicRow> = db::table(collection.table_name()).first().await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let id = row
        .0
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let joins = load_joins_for(collection, &id).await?;
    Ok(Some(to_wire_record(collection, &row.0, &joins)))
}

/// Validate and insert a new record into `collection`. Returns the created wire record.
pub async fn create(
    loaded: &LoadedModel,
    collection: &Collection,
    input: &Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let validated = validate_record(&loaded.model, collection, input, WriteMode::Create)?;
    let id = new_ulid();
    let now = now_utc();

    let mut values = Values::new().set("id", id.clone());
    for (col_name, val) in &validated.columns {
        values = push_value(values, col_name, val);
    }
    if collection.timestamps {
        values = values.set("created_at", now.clone()).set("updated_at", now);
    }
    if collection.versioned {
        values = values.set("version", 1_i64);
    }

    db::table(collection.table_name())
        .insert(values)
        .await
        .map_err(|e| format!("insert failed: {e}"))?;

    for (join_table, target_ids) in &validated.joins {
        for tid in target_ids {
            let mut jv = Values::new().set("source_id", id.clone());
            jv = push_value(jv, "target_id", tid);
            db::table(join_table.as_str())
                .insert(jv)
                .await
                .map_err(|e| format!("join insert failed: {e}"))?;
        }
    }

    get(collection, &id)
        .await
        .map_err(|e| format!("read back failed: {e}"))?
        .ok_or_else(|| "created record not found".to_owned())
}

/// Validate and partially update a record in `collection`.
/// If `expected_version` is provided on a versioned collection, enforces optimistic locking.
pub async fn patch(
    loaded: &LoadedModel,
    collection: &Collection,
    id: &str,
    input: &Map<String, Value>,
    expected_version: Option<i64>,
) -> Result<Map<String, Value>, String> {
    let existing = get(collection, id)
        .await
        .map_err(|e| format!("lookup failed: {e}"))?
        .ok_or_else(|| format!("record '{id}' not found"))?;

    let current_version = existing.get("version").and_then(Value::as_i64).unwrap_or(1);

    if collection.versioned
        && let Some(exp) = expected_version
        && exp != current_version
    {
        return Err(format!(
            "version conflict: expected {exp}, current is {current_version}"
        ));
    }

    let validated = validate_record(&loaded.model, collection, input, WriteMode::Patch)?;
    let mut values = Values::new();
    for (col_name, val) in &validated.columns {
        values = push_value(values, col_name, val);
    }
    if collection.timestamps {
        values = values.set("updated_at", now_utc());
    }
    if collection.versioned {
        values = values.set("version", current_version + 1);
    }

    if !validated.columns.is_empty() || collection.timestamps || collection.versioned {
        let mut q = db::table(collection.table_name()).filter(col("id").eq(id.to_owned()));
        if collection.versioned {
            q = q.filter(col("version").eq(current_version));
        }
        let affected = q
            .update(values)
            .await
            .map_err(|e| format!("update failed: {e}"))?;
        if affected == 0 {
            return Err("version conflict or record deleted".to_owned());
        }
    }

    for (join_table, target_ids) in &validated.joins {
        db::table(join_table.as_str())
            .filter(col("source_id").eq(id.to_owned()))
            .delete()
            .await
            .map_err(|e| format!("join delete failed: {e}"))?;
        for tid in target_ids {
            let mut jv = Values::new().set("source_id", id.to_owned());
            jv = push_value(jv, "target_id", tid);
            db::table(join_table.as_str())
                .insert(jv)
                .await
                .map_err(|e| format!("join insert failed: {e}"))?;
        }
    }

    get(collection, id)
        .await
        .map_err(|e| format!("read back failed: {e}"))?
        .ok_or_else(|| "updated record not found".to_owned())
}

/// Delete a record by ID. Returns true if a row was deleted.
pub async fn delete(collection: &Collection, id: &str) -> laravel::Result<bool> {
    let affected = db::table(collection.table_name())
        .filter(col("id").eq(id.to_owned()))
        .delete()
        .await?;
    Ok(affected > 0)
}
