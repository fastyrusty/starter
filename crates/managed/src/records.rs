//! Runtime content types over the API. `/api/v1/content-types` lists, reads (`types:read`),
//! creates, changes and deletes (`types:write`) the types the panel edits in `/admin/types`; their
//! records are entries of kind = the type's slug, written through `/api/v1/entries`
//! (`entries:write`) with `title`, `slug`, `status` and `metadata["field:<name>"]`, validated by
//! the type's fields as the panel validates them. The Go twin is `internal/managed/records.go`.

use std::collections::HashSet;

use admin::Row;
use admin::content_types::{self, ContentType, FieldRow, TypeValues};
use admin::util::{new_id, now, slugify};
use admin::values::Record;
use laravel::db::{self, Values, col};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::ManagedState;
use crate::adapter::{Entry, has_table, kind_label, stamps, text, version_of};
use crate::writes::{Actor, Done, Problem, Refused};

/// A content type as the API shows it.
#[derive(Clone, Debug, Serialize)]
pub struct TypeView {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub fields: Vec<FieldView>,
    /// The number of records.
    pub records: u64,
    /// The public list of published records.
    pub url: String,
    pub created_at: String,
    pub updated_at: String,
}

/// One field of a content type.
#[derive(Clone, Debug, Serialize)]
pub struct FieldView {
    pub name: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub required: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<admin::Choice>,
    /// `table.column` or `type:slug.field`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub relation: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub help: String,
}

/// The type list.
#[derive(Clone, Debug, Serialize)]
pub struct TypeList {
    pub data: Vec<TypeView>,
}

/// A type slug: lowercase words joined by dashes, starting with a letter (an entry kind).
fn type_slug_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 64 && b[0].is_ascii_lowercase() && slugify(s) == s
}

fn str_of<'a>(input: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, Refused> {
    match input.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim())),
        Some(_) => Err(Problem::invalid(key, format!("{key} is a string"))),
    }
}

/// `options` as the panel's text: a string `a:A, b:B`, a list of strings, or `{value, label}`.
fn options_text(v: &Value) -> Option<String> {
    match v {
        Value::Null => Some(String::new()),
        Value::String(s) => Some(s.clone()),
        Value::Array(items) => items
            .iter()
            .map(|i| match i {
                Value::String(s) => Some(s.replace([',', ':'], " ")),
                Value::Object(o) => {
                    let value = o.get("value").and_then(Value::as_str)?;
                    let label = o.get("label").and_then(Value::as_str).unwrap_or(value);
                    Some(format!(
                        "{}:{}",
                        value.replace([',', ':'], " "),
                        label.replace(',', " ")
                    ))
                }
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
            .map(|l| l.join(", ")),
        _ => None,
    }
}

fn field_rows(v: &Value) -> Result<Vec<FieldRow>, Refused> {
    let Some(items) = v.as_array() else {
        return Err(Problem::invalid(
            "fields",
            "fields is a list of {name, label, type, required, options, relation, help}",
        ));
    };
    let mut rows = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let Some(o) = item.as_object() else {
            return Err(Problem::invalid(
                &format!("fields.{i}"),
                "a field is an object",
            ));
        };
        for k in o.keys() {
            if ![
                "name", "label", "type", "required", "options", "relation", "help",
            ]
            .contains(&k.as_str())
            {
                return Err(Problem::invalid(
                    &format!("fields.{i}.{k}"),
                    format!("unknown field key {k}"),
                ));
            }
        }
        let s = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_owned);
        let options = match o.get("options") {
            None => None,
            Some(v) => Some(options_text(v).ok_or_else(|| {
                Problem::invalid(
                    &format!("fields.{i}.options"),
                    "options is \"a:A, b:B\", a list of strings or a list of {value, label}",
                )
            })?),
        };
        rows.push(FieldRow {
            name: s("name"),
            label: s("label"),
            kind: s("type"),
            required: o.get("required").and_then(Value::as_bool).unwrap_or(false),
            options,
            relation: s("relation"),
            help: s("help"),
        });
    }
    Ok(rows)
}

/// The first message of a panel validation error as an API problem.
fn first_error(errors: &laravel::validation::InvalidInput, prefix: &str) -> Refused {
    match errors.errors().iter().next() {
        Some((field, messages)) => Problem::invalid(
            &format!("{prefix}{field}"),
            messages.first().cloned().unwrap_or_default(),
        ),
        None => Problem::invalid("body", "invalid"),
    }
}

/// The names a content type's records store in their document.
fn declared(ct: &ContentType) -> HashSet<String> {
    ct.fields.iter().map(|f| f.name.clone()).collect()
}

impl ManagedState {
    fn type_view(ct: &ContentType, row: &Record, records: u64) -> TypeView {
        let (created_at, updated_at) = stamps(row);
        TypeView {
            id: ct.id.clone(),
            slug: ct.slug.clone(),
            name: ct.name.clone(),
            description: ct.description.clone(),
            icon: ct.icon.clone(),
            fields: ct
                .fields
                .iter()
                .map(|f| FieldView {
                    name: f.name.clone(),
                    label: f.label.clone(),
                    kind: f.kind.as_str().to_owned(),
                    required: f.required,
                    options: f.options.clone(),
                    relation: content_types::relation_text(&f.relation),
                    help: f.help.clone().unwrap_or_default(),
                })
                .collect(),
            records,
            url: format!("/c/{}", ct.slug),
            created_at,
            updated_at,
        }
    }

    async fn view_of(ct: &ContentType) -> laravel::Result<Option<TypeView>> {
        let row: Option<Row> = db::table("content_types")
            .filter(col("id").eq(ct.id.clone()))
            .first()
            .await?;
        let Some(row) = row else { return Ok(None) };
        let records = db::table("content_records")
            .filter(col("type_id").eq(ct.id.clone()))
            .count()
            .await?;
        Ok(Some(Self::type_view(ct, &row.0, records)))
    }

    /// Every content type, by name.
    pub(crate) async fn types_of(&self) -> laravel::Result<TypeList> {
        let mut data = Vec::new();
        if has_table("content_types").await {
            for ct in ContentType::all().await? {
                if let Some(v) = Self::view_of(&ct).await? {
                    data.push(v);
                }
            }
        }
        Ok(TypeList { data })
    }

    /// The content type with this id or slug.
    pub(crate) async fn content_type(&self, key: &str) -> laravel::Result<Option<ContentType>> {
        if !has_table("content_types").await {
            return Ok(None);
        }
        Ok(match ContentType::find(key).await? {
            Some(ct) => Some(ct),
            None => ContentType::find_by_slug(key).await?,
        })
    }

    pub(crate) async fn type_of(&self, key: &str) -> laravel::Result<Option<TypeView>> {
        match self.content_type(key).await? {
            Some(ct) => Self::view_of(&ct).await,
            None => Ok(None),
        }
    }

    /// Validates a type body (`current` = the type a PUT changes) into what a save writes.
    async fn type_values(
        &self,
        input: &Map<String, Value>,
        current: Option<&ContentType>,
    ) -> laravel::Result<Result<TypeValues, Refused>> {
        macro_rules! take {
            ($e:expr) => {
                match $e {
                    Ok(v) => v,
                    Err(p) => return Ok(Err(p)),
                }
            };
        }
        for k in input.keys() {
            if ![
                "id",
                "slug",
                "name",
                "description",
                "icon",
                "fields",
                "records",
                "url",
                "created_at",
                "updated_at",
            ]
            .contains(&k.as_str())
            {
                return Ok(Err(Problem::invalid(k, format!("unknown field {k}"))));
            }
        }
        let name = take!(str_of(input, "name"))
            .map(str::to_owned)
            .or_else(|| current.map(|c| c.name.clone()))
            .unwrap_or_default();
        if name.is_empty() || name.chars().count() > 120 {
            return Ok(Err(Problem::invalid(
                "name",
                "name is a string of 1 to 120 characters",
            )));
        }
        let slug = take!(str_of(input, "slug"))
            .map(str::to_owned)
            .or_else(|| current.map(|c| c.slug.clone()))
            .unwrap_or_default();
        if !type_slug_ok(&slug) {
            return Ok(Err(Problem::invalid(
                "slug",
                "slug is lowercase ASCII words joined by dashes, starting with a letter (at most 64)",
            )));
        }
        if current.is_none_or(|c| c.slug != slug) {
            if content_types::RESERVED_SLUGS.contains(&slug.as_str())
                || kind_label(&slug).is_some()
                || has_table(&slug).await
                || has_table(&slug.replace('-', "_")).await
            {
                return Ok(Err(Problem::invalid(
                    "slug",
                    format!(
                        "{slug} is used by the site (a built-in kind, a table or a panel page)"
                    ),
                )));
            }
            if content_types::slug_taken(&slug, current.map(|c| c.id.as_str())).await? {
                return Ok(Err(Problem::invalid(
                    "slug",
                    format!("another content type has the slug {slug}"),
                )));
            }
        }
        let description = take!(str_of(input, "description"))
            .map(str::to_owned)
            .or_else(|| current.map(|c| c.description.clone()))
            .unwrap_or_default();
        if description.chars().count() > 500 {
            return Ok(Err(Problem::invalid(
                "description",
                "description is at most 500 characters",
            )));
        }
        let icon = take!(str_of(input, "icon"))
            .map(str::to_owned)
            .filter(|s| !s.is_empty())
            .or_else(|| current.map(|c| c.icon.clone()))
            .unwrap_or_else(|| "database".into());
        if icon.chars().count() > 40 {
            return Ok(Err(Problem::invalid(
                "icon",
                "icon is at most 40 characters",
            )));
        }
        let fields = match input.get("fields") {
            Some(v) => {
                let rows = take!(field_rows(v));
                match content_types::build_fields(&rows) {
                    Ok(f) => f,
                    Err(e) => return Ok(Err(first_error(&e, ""))),
                }
            }
            None => match current {
                Some(c) => c.fields.clone(),
                None => {
                    return Ok(Err(Problem::invalid("fields", "Add at least one field.")));
                }
            },
        };
        Ok(Ok(TypeValues {
            name,
            slug,
            description,
            icon,
            fields,
        }))
    }

    /// `POST /content-types`.
    pub(crate) async fn create_type(
        &self,
        _who: &Actor,
        input: &Map<String, Value>,
    ) -> Done<TypeView> {
        if !has_table("content_types").await {
            return Ok(Err(Problem::invalid(
                "body",
                "this site has no content types table",
            )));
        }
        let values = match self.type_values(input, None).await? {
            Ok(v) => v,
            Err(p) => return Ok(Err(p)),
        };
        let id = content_types::save(None, &values).await?;
        match self.type_of(&id).await? {
            Some(v) => Ok(Ok(v)),
            None => Ok(Err(Problem::not_found())),
        }
    }

    /// `PUT /content-types/{id}`: the keys sent change, the others stay.
    pub(crate) async fn update_type(
        &self,
        _who: &Actor,
        key: &str,
        input: &Map<String, Value>,
    ) -> Done<TypeView> {
        let Some(ct) = self.content_type(key).await? else {
            return Ok(Err(Problem::not_found()));
        };
        let values = match self.type_values(input, Some(&ct)).await? {
            Ok(v) => v,
            Err(p) => return Ok(Err(p)),
        };
        content_types::save(Some(&ct.id), &values).await?;
        match self.type_of(&ct.id).await? {
            Some(v) => Ok(Ok(v)),
            None => Ok(Err(Problem::not_found())),
        }
    }

    /// `DELETE /content-types/{id}`: the type and its records (each record's last snapshot stays
    /// in the revisions).
    pub(crate) async fn delete_type(&self, who: &Actor, key: &str) -> Done<()> {
        let Some(ct) = self.content_type(key).await? else {
            return Ok(Err(Problem::not_found()));
        };
        let names = declared(&ct);
        db::transaction(async |_tx| {
            let rows: Vec<Row> = db::table("content_records")
                .filter(col("type_id").eq(ct.id.clone()))
                .get()
                .await?;
            for r in &rows {
                let entry = self.record_entry(&ct.slug, &names, &r.0);
                self.revise(
                    "entry",
                    &entry.id,
                    &ct.slug,
                    entry.version + 1,
                    &entry,
                    who,
                    "deleted",
                )
                .await?;
            }
            content_types::delete(&ct.id).await?;
            Ok(Ok(()))
        })
        .await
    }

    // Records of the runtime types as entries.

    /// The runtime content type of an entry kind (never a built-in kind).
    pub(crate) async fn runtime_kind(&self, kind: &str) -> laravel::Result<Option<ContentType>> {
        if kind.is_empty() || kind_label(kind).is_some() || !has_table("content_types").await {
            return Ok(None);
        }
        ContentType::find_by_slug(kind).await
    }

    /// The record with this id and its type.
    pub(crate) async fn record_of(&self, id: &str) -> laravel::Result<Option<(ContentType, Row)>> {
        if !has_table("content_records").await {
            return Ok(None);
        }
        let row: Option<Row> = db::table("content_records")
            .filter(col("id").eq(id.to_owned()))
            .first()
            .await?;
        let Some(row) = row else { return Ok(None) };
        Ok(ContentType::find(&text(&row.0, "type_id"))
            .await?
            .map(|ct| (ct, row)))
    }

    /// Maps an entry body onto a record: the columns (title, slug) and the document, validated
    /// by the type's fields. `current` is the stored record of an update.
    #[allow(clippy::type_complexity)]
    fn record_fields(
        &self,
        ct: &ContentType,
        input: &Map<String, Value>,
        current: Option<&Record>,
    ) -> Result<(Option<String>, Option<String>, Map<String, Value>), Refused> {
        let names = declared(ct);
        let mut doc: Map<String, Value> = current
            .and_then(|r| serde_json::from_str::<Value>(&text(r, "data_json")).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        if let Some(r) = current {
            doc.entry("status")
                .or_insert_with(|| Value::from(text(r, "status")));
        }
        let mut title = None;
        let mut slug = None;
        for (k, x) in input {
            match k.as_str() {
                "id" | "kind" | "version" | "created_at" | "updated_at" => {}
                "locale" => {
                    if x.as_str() != Some(self.locale.as_str()) {
                        return Err(Problem::invalid(
                            "locale",
                            format!("this site has one locale: {}", self.locale),
                        ));
                    }
                }
                "visibility" => {
                    if x.as_str() != Some("public") {
                        return Err(Problem::invalid(
                            "visibility",
                            "only public entries are supported",
                        ));
                    }
                }
                "title" => match x.as_str().map(str::trim) {
                    Some(s) if !s.is_empty() => {
                        if names.contains("title") {
                            doc.insert("title".into(), Value::from(s));
                        }
                        title = Some(s.to_owned());
                    }
                    _ => {
                        return Err(Problem::invalid(
                            "title",
                            "title must be a non-empty string",
                        ));
                    }
                },
                "slug" => match x.as_str() {
                    Some(s) if !s.is_empty() && slugify(s) == s => {
                        if names.contains("slug") {
                            doc.insert("slug".into(), Value::from(s));
                        }
                        slug = Some(s.to_owned());
                    }
                    _ => {
                        return Err(Problem::invalid(
                            "slug",
                            "slug must be lowercase ASCII words joined by dashes",
                        ));
                    }
                },
                "status" => match x.as_str() {
                    Some(s @ ("draft" | "published")) => {
                        doc.insert("status".into(), Value::from(s));
                    }
                    _ => {
                        return Err(Problem::invalid(
                            "status",
                            "status must be one of draft, published",
                        ));
                    }
                },
                "metadata" => {
                    let Some(m) = x.as_object() else {
                        return Err(Problem::invalid(
                            "metadata",
                            "metadata is {\"field:<name>\": {value}}",
                        ));
                    };
                    for (mk, mv) in m {
                        if mk == "url" {
                            continue;
                        }
                        let Some(name) = mk.strip_prefix("field:").filter(|n| names.contains(*n))
                        else {
                            return Err(Problem::invalid(
                                &format!("metadata.{mk}"),
                                format!(
                                    "unknown metadata key {mk} (the type's fields are field:<name>)"
                                ),
                            ));
                        };
                        let val = mv
                            .as_object()
                            .filter(|o| o.len() == 1)
                            .and_then(|o| o.get("value"))
                            .unwrap_or(mv)
                            .clone();
                        doc.insert(name.to_owned(), val);
                    }
                }
                other => {
                    return Err(Problem::invalid(
                        other,
                        format!("a {} entry has no {other}", ct.slug),
                    ));
                }
            }
        }
        let checked = admin::values::coerce(&ct.record_fields(), &doc)
            .map_err(|e| first_error(&e, "metadata.field:"))?;
        // Without a top-level title, the record keeps the panel's rule: its title or name field.
        let title = title.or_else(|| {
            ["title", "name"]
                .iter()
                .filter(|n| names.contains(**n))
                .find_map(|n| checked.get(*n).and_then(Value::as_str))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        });
        Ok((title, slug, checked))
    }

    async fn record_slug_free(type_id: &str, slug: &str, id: &str) -> laravel::Result<bool> {
        Ok(db::table("content_records")
            .filter(
                col("type_id").eq(type_id.to_owned())
                    & col("slug").eq(slug.to_owned())
                    & col("id").ne(id.to_owned()),
            )
            .count()
            .await?
            == 0)
    }

    async fn record_entry_by_id(
        &self,
        ct: &ContentType,
        id: &str,
    ) -> laravel::Result<Option<Entry>> {
        let row: Option<Row> = db::table("content_records")
            .filter(col("id").eq(id.to_owned()))
            .first()
            .await?;
        Ok(row.map(|r| self.record_entry(&ct.slug, &declared(ct), &r.0)))
    }

    /// A new record of `ct` (`id`/`version` set when a revision is restored).
    pub(crate) async fn create_record(
        &self,
        who: &Actor,
        ct: &ContentType,
        input: &Map<String, Value>,
        restore: Option<(&str, i64)>,
        reason: &str,
    ) -> Done<Entry> {
        let named = |v: Option<&Value>| {
            v.map(|v| v.get("value").unwrap_or(v))
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
        };
        let meta = input.get("metadata");
        if !named(input.get("title"))
            && !named(meta.and_then(|m| m.get("field:title")))
            && !named(meta.and_then(|m| m.get("field:name")))
        {
            return Ok(Err(Problem::invalid("title", "title is required")));
        }
        let (title, slug, doc) = match self.record_fields(ct, input, None) {
            Ok(v) => v,
            Err(p) => return Ok(Err(p)),
        };
        let Some(title) = title else {
            return Ok(Err(Problem::invalid("title", "title is required")));
        };
        db::transaction(async |_tx| {
            let base = slug.unwrap_or_else(|| slugify(&title));
            let base = if base.is_empty() {
                "entry".to_owned()
            } else {
                base
            };
            let mut free = None;
            for i in 1..1000 {
                let attempt = if i == 1 {
                    base.clone()
                } else {
                    format!("{base}-{i}")
                };
                if Self::record_slug_free(&ct.id, &attempt, "").await? {
                    free = Some(attempt);
                    break;
                }
            }
            let Some(slug) = free else {
                return Ok(Err(Problem::invalid("slug", "no free slug")));
            };
            let (id, version) = match restore {
                Some((id, v)) => (id.to_owned(), v),
                None => (new_id(), 1),
            };
            let status = doc
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("draft")
                .to_owned();
            let stamp = now();
            db::table("content_records")
                .insert(
                    Values::new()
                        .set("id", id.clone())
                        .set("type_id", ct.id.clone())
                        .set("title", title.clone())
                        .set("slug", slug)
                        .set("status", status)
                        .set("data_json", Value::Object(doc.clone()).to_string())
                        .set("version", version)
                        .set("created_at", stamp.clone())
                        .set("updated_at", stamp),
                )
                .await?;
            let Some(entry) = self.record_entry_by_id(ct, &id).await? else {
                return Ok(Err(Problem::not_found()));
            };
            self.revise("entry", &id, &ct.slug, entry.version, &entry, who, reason)
                .await?;
            Ok(Ok(entry))
        })
        .await
    }

    /// Changes the fields `input` carries on a record; bumps the version, keeps a revision.
    pub(crate) async fn update_record(
        &self,
        who: &Actor,
        ct: &ContentType,
        id: &str,
        input: &Map<String, Value>,
        if_match: i64,
        reason: &str,
    ) -> Done<Entry> {
        db::transaction(async |_tx| {
            let row: Option<Row> = db::table("content_records")
                .filter(col("id").eq(id.to_owned()))
                .lock_for_update()
                .first()
                .await?;
            let Some(row) = row else {
                return Ok(Err(Problem::not_found()));
            };
            let current = self.record_entry(&ct.slug, &declared(ct), &row.0);
            if let Some(k) = input.get("kind").and_then(Value::as_str)
                && k != ct.slug
            {
                return Ok(Err(Problem::invalid(
                    "kind",
                    "the kind of an entry cannot change",
                )));
            }
            if let Err(p) = self.conflict(&current, current.version, input, if_match) {
                return Ok(Err(p));
            }
            let (title, slug, doc) = match self.record_fields(ct, input, Some(&row.0)) {
                Ok(v) => v,
                Err(p) => return Ok(Err(p)),
            };
            let mut values = Values::new()
                .set(
                    "status",
                    doc.get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("draft")
                        .to_owned(),
                )
                .set("data_json", Value::Object(doc.clone()).to_string())
                .set("version", current.version + 1)
                .set("updated_at", now());
            if let Some(t) = title {
                values = values.set("title", t);
            }
            if let Some(s) = slug {
                if !Self::record_slug_free(&ct.id, &s, id).await? {
                    return Ok(Err(Problem::invalid(
                        "slug",
                        format!("another {} entry has the slug {s}", ct.slug),
                    )));
                }
                values = values.set("slug", s);
            }
            db::table("content_records")
                .filter(col("id").eq(id.to_owned()))
                .update(values)
                .await?;
            let Some(entry) = self.record_entry_by_id(ct, id).await? else {
                return Ok(Err(Problem::not_found()));
            };
            self.revise("entry", id, &ct.slug, entry.version, &entry, who, reason)
                .await?;
            Ok(Ok(entry))
        })
        .await
    }

    /// Removes a record; its last snapshot stays in the revisions.
    pub(crate) async fn delete_record(
        &self,
        who: &Actor,
        ct: &ContentType,
        id: &str,
        if_match: i64,
    ) -> Done<()> {
        db::transaction(async |_tx| {
            let row: Option<Row> = db::table("content_records")
                .filter(col("id").eq(id.to_owned()))
                .lock_for_update()
                .first()
                .await?;
            let Some(row) = row else {
                return Ok(Err(Problem::not_found()));
            };
            let current = self.record_entry(&ct.slug, &declared(ct), &row.0);
            if let Err(p) = self.conflict(&current, current.version, &Map::new(), if_match) {
                return Ok(Err(p));
            }
            self.revise(
                "entry",
                id,
                &ct.slug,
                current.version + 1,
                &current,
                who,
                "deleted",
            )
            .await?;
            db::table("content_records")
                .filter(col("id").eq(id.to_owned()))
                .delete()
                .await?;
            Ok(Ok(()))
        })
        .await
    }

    /// The version a restored (re-created) record continues from.
    pub(crate) async fn next_version(id: &str) -> laravel::Result<i64> {
        let rows: Vec<Row> = db::table(crate::writes::REVISIONS)
            .filter(col("resource").eq("entry") & col("record_id").eq(id.to_owned()))
            .get()
            .await?;
        Ok(rows.iter().map(|r| version_of(&r.0)).max().unwrap_or(0) + 1)
    }
}
