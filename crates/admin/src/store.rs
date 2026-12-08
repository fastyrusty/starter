//! Generic storage for resources: a real table (`Source::Table`) or rows of `content_records`
//! with a JSON document (`Source::Records`) for runtime content types.
//!
//! Every write goes through this module, so the storage format stays the portable one in
//! `docs/contracts.md`: text ULID ids, ISO-8601 UTC text timestamps, JSON documents as text.

use std::collections::HashMap;

use laravel::db::{self, FromRow, Row as DbRow, Values, col};
use serde_json::{Map, Value};

use crate::schema::{Choice, Relation};
use crate::util::{new_id, now};
use crate::values::Record;

/// A row decoded into JSON values, whatever its columns are.
#[derive(Debug, Clone, Default)]
pub struct Row(pub Record);

impl FromRow for Row {
    fn from_row(row: &DbRow) -> laravel::Result<Self> {
        let mut map = Map::new();
        let names: Vec<String> = row.column_names().into_iter().map(str::to_owned).collect();
        for (index, name) in names.into_iter().enumerate() {
            let value = if let Ok(v) = row.try_get::<Option<i64>>(index) {
                v.map(Value::from).unwrap_or(Value::Null)
            } else if let Ok(v) = row.try_get::<Option<f64>>(index) {
                v.map(Value::from).unwrap_or(Value::Null)
            } else if let Ok(v) = row.try_get::<Option<String>>(index) {
                v.map(Value::String).unwrap_or(Value::Null)
            } else {
                Value::Null
            };
            map.insert(name, value);
        }
        Ok(Row(map))
    }
}

/// Where a resource's records live.
#[derive(Clone, Debug)]
pub enum Source {
    /// A plain table.
    Table(String),
    /// Records of the content type with this id (`content_records.type_id`).
    Records {
        /// `content_types.id`.
        type_id: String,
    },
}

/// What a list page asks for.
#[derive(Clone, Debug, Default)]
pub struct ListQuery {
    /// Search text.
    pub search: Option<String>,
    /// Columns the search looks in.
    pub search_columns: Vec<String>,
    /// `(column, value)` equality filters.
    pub filters: Vec<(String, String)>,
    /// `(column, descending)`.
    pub sort: (String, bool),
    /// 1-based page.
    pub page: u64,
    /// Rows per page.
    pub per_page: u64,
}

/// One page of records.
pub struct Page {
    /// The records.
    pub rows: Vec<Record>,
    /// Rows matching the query.
    pub total: u64,
    /// This page (1-based).
    pub page: u64,
    /// Number of pages.
    pub pages: u64,
}

fn set(values: Values, column: &str, value: &Value) -> Values {
    match value {
        Value::Null => values.set(column, None::<String>),
        Value::Bool(b) => values.set(column, i64::from(*b)),
        Value::Number(n) => match n.as_i64() {
            Some(i) => values.set(column, i),
            None => values.set(column, n.as_f64().unwrap_or_default()),
        },
        Value::String(s) => values.set(column, s.clone()),
        other => values.set(column, other.to_string()),
    }
}

fn eq_condition(column: &str, value: &str) -> db::Condition {
    match value.parse::<i64>() {
        Ok(n) if value == "0" || value == "1" => col(column).eq(n),
        _ => col(column).eq(value.to_owned()),
    }
}

fn document(row: &Record) -> Record {
    let mut doc: Record = row
        .get("data_json")
        .and_then(Value::as_str)
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    for key in ["id", "type_id", "created_at", "updated_at"] {
        if let Some(v) = row.get(key) {
            doc.insert(key.to_owned(), v.clone());
        }
    }
    doc
}

fn matches_text(value: Option<&Value>, needle: &str) -> bool {
    match value {
        Some(Value::String(s)) => s.to_lowercase().contains(needle),
        Some(Value::Number(n)) => n.to_string().contains(needle),
        _ => false,
    }
}

fn compare(a: Option<&Value>, b: Option<&Value>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(Value::Number(x)), Some(Value::Number(y))) => x
            .as_f64()
            .partial_cmp(&y.as_f64())
            .unwrap_or(std::cmp::Ordering::Equal),
        (Some(Value::String(x)), Some(Value::String(y))) => x.to_lowercase().cmp(&y.to_lowercase()),
        (None | Some(Value::Null), Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None | Some(Value::Null)) => std::cmp::Ordering::Greater,
        _ => std::cmp::Ordering::Equal,
    }
}

impl Source {
    /// One page of records matching the query.
    pub async fn list(&self, query: &ListQuery) -> laravel::Result<Page> {
        let per_page = query.per_page.max(1);
        let page = query.page.max(1);
        match self {
            Source::Table(table) => {
                let mut builder = db::table(table.as_str());
                if let Some(q) = query.search.as_deref().filter(|q| !q.is_empty()) {
                    let conditions: Vec<db::Condition> = query
                        .search_columns
                        .iter()
                        .map(|c| col(c.as_str()).contains(q))
                        .collect();
                    if !conditions.is_empty() {
                        builder = builder.filter(db::any(conditions));
                    }
                }
                for (column, value) in &query.filters {
                    builder = builder.filter(eq_condition(column, value));
                }
                let total = builder.count().await?;
                let pages = total.div_ceil(per_page).max(1);
                let (sort, desc) = &query.sort;
                let order = if *desc {
                    col(sort.as_str()).desc()
                } else {
                    col(sort.as_str()).asc()
                };
                let rows: Vec<Row> = builder
                    .order_by(order)
                    .order_by(col("id").desc())
                    .limit(per_page)
                    .offset((page - 1) * per_page)
                    .get()
                    .await?;
                Ok(Page {
                    rows: rows.into_iter().map(|r| r.0).collect(),
                    total,
                    page,
                    pages,
                })
            }
            Source::Records { .. } => {
                let mut docs = self.all().await?;
                if let Some(q) = query.search.as_deref().filter(|q| !q.is_empty()) {
                    let needle = q.to_lowercase();
                    docs.retain(|doc| {
                        query
                            .search_columns
                            .iter()
                            .any(|c| matches_text(doc.get(c), &needle))
                    });
                }
                for (column, value) in &query.filters {
                    docs.retain(|doc| match doc.get(column) {
                        Some(Value::String(s)) => s == value,
                        Some(Value::Number(n)) => n.to_string() == *value,
                        _ => false,
                    });
                }
                let (sort, desc) = &query.sort;
                docs.sort_by(|a, b| {
                    let ord = compare(a.get(sort), b.get(sort));
                    if *desc { ord.reverse() } else { ord }
                });
                let total = docs.len() as u64;
                let pages = total.div_ceil(per_page).max(1);
                let rows = docs
                    .into_iter()
                    .skip(((page - 1) * per_page) as usize)
                    .take(per_page as usize)
                    .collect();
                Ok(Page {
                    rows,
                    total,
                    page,
                    pages,
                })
            }
        }
    }

    /// Every record (content types only, or small tables).
    pub async fn all(&self) -> laravel::Result<Vec<Record>> {
        match self {
            Source::Table(table) => {
                let rows: Vec<Row> = db::table(table.as_str())
                    .order_by(col("id").asc())
                    .get()
                    .await?;
                Ok(rows.into_iter().map(|r| r.0).collect())
            }
            Source::Records { type_id } => {
                let rows: Vec<Row> = db::table("content_records")
                    .filter(col("type_id").eq(type_id.clone()))
                    .order_by(col("created_at").desc())
                    .get()
                    .await?;
                Ok(rows.iter().map(|r| document(&r.0)).collect())
            }
        }
    }

    /// The record with this id.
    pub async fn find(&self, id: &str) -> laravel::Result<Option<Record>> {
        match self {
            Source::Table(table) => {
                let row: Option<Row> = db::table(table.as_str())
                    .filter(col("id").eq(id.to_owned()))
                    .first()
                    .await?;
                Ok(row.map(|r| r.0))
            }
            Source::Records { type_id } => {
                let row: Option<Row> = db::table("content_records")
                    .filter(col("id").eq(id.to_owned()) & col("type_id").eq(type_id.clone()))
                    .first()
                    .await?;
                Ok(row.map(|r| document(&r.0)))
            }
        }
    }

    /// Number of records.
    pub async fn count(&self) -> laravel::Result<u64> {
        match self {
            Source::Table(table) => db::table(table.as_str()).count().await,
            Source::Records { type_id } => {
                db::table("content_records")
                    .filter(col("type_id").eq(type_id.clone()))
                    .count()
                    .await
            }
        }
    }

    /// Whether another record already has `value` in `column`.
    pub async fn taken(
        &self,
        column: &str,
        value: &Value,
        except: Option<&str>,
    ) -> laravel::Result<bool> {
        let Some(text) = value
            .as_str()
            .map(str::to_owned)
            .or_else(|| value.as_i64().map(|n| n.to_string()))
        else {
            return Ok(false);
        };
        match self {
            Source::Table(table) => {
                let mut builder = db::table(table.as_str()).filter(col(column).eq(text));
                if let Some(id) = except {
                    builder = builder.filter(col("id").ne(id.to_owned()));
                }
                builder.exists().await
            }
            Source::Records { .. } => {
                let all = self.all().await?;
                Ok(all.iter().any(|doc| {
                    doc.get(column).is_some_and(|v| v == value)
                        && doc.get("id").and_then(Value::as_str) != except
                }))
            }
        }
    }

    /// Insert and return the new id. `title`/`slug`/`status` of a content record are mirrored
    /// into real columns so they can be indexed and queried without JSON functions.
    pub async fn insert(&self, record: &Record, timestamps: bool) -> laravel::Result<String> {
        let id = record
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(new_id);
        let stamp = now();
        match self {
            Source::Table(table) => {
                let mut values = Values::new().set("id", id.clone());
                for (key, value) in record {
                    if key != "id" {
                        values = set(values, key, value);
                    }
                }
                if timestamps {
                    values = values
                        .set("created_at", stamp.clone())
                        .set("updated_at", stamp);
                }
                db::table(table.as_str()).insert(values).await?;
            }
            Source::Records { type_id } => {
                let values = record_columns(record)
                    .set("id", id.clone())
                    .set("type_id", type_id.clone())
                    .set("created_at", stamp.clone())
                    .set("updated_at", stamp);
                db::table("content_records").insert(values).await?;
            }
        }
        Ok(id)
    }

    /// Write the given columns of one record.
    pub async fn update(&self, id: &str, record: &Record, timestamps: bool) -> laravel::Result<()> {
        match self {
            Source::Table(table) => {
                let mut values = Values::new();
                for (key, value) in record {
                    if key != "id" {
                        values = set(values, key, value);
                    }
                }
                if timestamps {
                    values = values.set("updated_at", now());
                }
                db::table(table.as_str())
                    .filter(col("id").eq(id.to_owned()))
                    .update(values)
                    .await?;
            }
            Source::Records { type_id } => {
                let mut merged = self.find(id).await?.unwrap_or_default();
                for (key, value) in record {
                    merged.insert(key.clone(), value.clone());
                }
                let values = record_columns(&merged).set("updated_at", now());
                db::table("content_records")
                    .filter(col("id").eq(id.to_owned()) & col("type_id").eq(type_id.clone()))
                    .update(values)
                    .await?;
            }
        }
        Ok(())
    }

    /// Set one column on several records (bulk actions); returns how many changed.
    pub async fn set_column(
        &self,
        ids: &[String],
        column: &str,
        value: &Value,
        timestamps: bool,
    ) -> laravel::Result<u64> {
        let mut changed = 0;
        for id in ids {
            let mut record = Record::new();
            record.insert(column.to_owned(), value.clone());
            self.update(id, &record, timestamps).await?;
            changed += 1;
        }
        Ok(changed)
    }

    /// Delete records by id; returns how many were deleted.
    pub async fn delete(&self, ids: &[String]) -> laravel::Result<u64> {
        if ids.is_empty() {
            return Ok(0);
        }
        let ids = ids.to_vec();
        match self {
            Source::Table(table) => {
                db::table(table.as_str())
                    .filter(col("id").is_in(ids))
                    .delete()
                    .await
            }
            Source::Records { type_id } => {
                db::table("content_records")
                    .filter(col("id").is_in(ids) & col("type_id").eq(type_id.clone()))
                    .delete()
                    .await
            }
        }
    }
}

fn record_columns(record: &Record) -> Values {
    let pick = |key: &str| record.get(key).and_then(|v| v.as_str().map(str::to_owned));
    let title = pick("title").or_else(|| pick("name")).unwrap_or_default();
    let mut doc = record.clone();
    for key in ["id", "type_id", "created_at", "updated_at"] {
        doc.remove(key);
    }
    Values::new()
        .set("title", title)
        .set("slug", pick("slug"))
        .set(
            "status",
            pick("status").unwrap_or_else(|| "published".into()),
        )
        .set("data_json", Value::Object(doc).to_string())
}

/// Options for a relation field: every row of the target as `{value: id, label}`.
pub async fn relation_options(relation: &Relation) -> laravel::Result<Vec<Choice>> {
    let rows = relation_rows(relation).await?;
    let mut options: Vec<Choice> = rows
        .iter()
        .filter_map(|row| {
            let id = row.get("id")?.as_str()?.to_owned();
            let label = row
                .get(&relation.label)
                .map(display)
                .unwrap_or_else(|| id.clone());
            Some(Choice { value: id, label })
        })
        .collect();
    options.sort_by_key(|a| a.label.to_lowercase());
    Ok(options)
}

/// Id → label for a relation target, for table cells.
pub async fn relation_labels(relation: &Relation) -> laravel::Result<HashMap<String, String>> {
    Ok(relation_options(relation)
        .await?
        .into_iter()
        .map(|c| (c.value, c.label))
        .collect())
}

async fn relation_rows(relation: &Relation) -> laravel::Result<Vec<Record>> {
    if relation.content_type {
        let type_id: Option<String> = db::table("content_types")
            .filter(col("slug").eq(relation.target.clone()))
            .value("id")
            .await?;
        match type_id {
            Some(type_id) => Source::Records { type_id }.all().await,
            None => Ok(Vec::new()),
        }
    } else {
        Source::Table(relation.target.clone()).all().await
    }
}

/// A value as plain text for tables and labels.
pub fn display(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
