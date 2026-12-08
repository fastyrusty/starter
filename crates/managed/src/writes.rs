//! Writes: create, update and delete entries, terms and comments; the primary menu; the site
//! description. The conflict policy is last-write-wins (the Regular license): every save from the
//! API, MCP, Studio or the built-in agent updates the row, bumps its `version` and appends a
//! revision, so history is never lost. With `BUILDY_STRICT_VERSIONS=1` (the Extended license) a
//! write that names a stale version (body `version` or `If-Match`) gets a 409 with a field diff.
//! Validation runs before the first write of a transaction, so a refused request changes nothing.
//! The Go twin is `internal/managed/writes.go` in fastygo/laravel-starter.

use std::collections::BTreeMap;

use admin::Row;
use admin::util::{new_id, now, slugify};
use laravel::db::{self, Values, col};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::ManagedState;
use crate::adapter::{
    Comment, Entry, Menu, Settings, Source, TAXONOMIES, Term, has_table, int, stamp, text,
    version_of,
};

pub(crate) const REVISIONS: &str = "revisions";

/// Who writes: recorded on the revision.
#[derive(Clone, Debug)]
pub(crate) struct Actor {
    /// `token:<id>`, `admin` or `host:<name>`.
    pub id: String,
    /// `api`, `mcp`, `admin`, `studio` or `agent`.
    pub source: String,
}

/// An API error with its status (409 carries the diff, 422 the invalid field).
#[derive(Debug)]
pub(crate) struct Problem {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
    pub field: String,
    pub details: Option<Value>,
}

impl Problem {
    pub(crate) fn invalid(field: &str, message: impl Into<String>) -> Box<Self> {
        Box::new(Self {
            status: 422,
            code: "invalid",
            message: message.into(),
            field: field.to_owned(),
            details: None,
        })
    }

    pub(crate) fn refused(
        status: u16,
        code: &'static str,
        message: &str,
        field: &str,
    ) -> Box<Self> {
        Box::new(Self {
            status,
            code,
            message: message.to_owned(),
            field: field.to_owned(),
            details: None,
        })
    }

    pub(crate) fn not_found() -> Box<Self> {
        Box::new(Self {
            status: 404,
            code: "not_found",
            message: "not found".into(),
            field: String::new(),
            details: None,
        })
    }

    pub(crate) fn body(&self) -> Value {
        let mut v = json!({"error": self.code, "message": self.message});
        if !self.field.is_empty() {
            v["field"] = Value::from(self.field.clone());
        }
        if let Some(d) = &self.details {
            v["details"] = d.clone();
        }
        v
    }
}

/// A write answers the stored record or the problem that refused it.
pub(crate) type Refused = Box<Problem>;
pub(crate) type Done<T> = laravel::Result<Result<T, Refused>>;

macro_rules! refuse {
    ($problem:expr) => {
        return Ok(Err($problem))
    };
}

macro_rules! check {
    ($result:expr) => {
        match $result {
            Ok(v) => v,
            Err(p) => return Ok(Err(p)),
        }
    };
}

/// A column value of a write.
#[derive(Clone, Debug, PartialEq)]
enum Cell {
    Text(String),
    Int(i64),
    Null,
}

type Fields = BTreeMap<&'static str, Cell>;

fn values_of(fields: &Fields) -> Values {
    let mut v = Values::new();
    for (k, cell) in fields {
        v = match cell {
            Cell::Text(s) => v.set(*k, s.clone()),
            Cell::Int(n) => v.set(*k, *n),
            Cell::Null => v.set(*k, Option::<String>::None),
        };
    }
    v
}

fn null_if_empty(s: &str) -> Cell {
    if s.is_empty() {
        Cell::Null
    } else {
        Cell::Text(s.to_owned())
    }
}

fn bit(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => Some(i64::from(n.as_f64().is_some_and(|f| f != 0.0))),
        _ => None,
    }
}

fn whole(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| {
            let f = n.as_f64()?;
            #[allow(clippy::cast_possible_truncation)]
            (f.fract() == 0.0 && f.abs() < 9.0e15).then_some(f as i64)
        }),
        _ => None,
    }
}

/// An RFC 3339 UTC time ("Z" or "+00:00") in the starter's storage format; `None` when it is
/// anything else. "" clears the value.
fn time_text(v: &Value) -> Option<String> {
    let s = v.as_str()?.trim();
    if s.is_empty() {
        return Some(String::new());
    }
    let s = s
        .strip_suffix("+00:00")
        .map_or_else(|| s.to_owned(), |t| format!("{t}Z"));
    let b = s.as_bytes();
    if b.len() < 20 || b[10] != b'T' || !s.ends_with('Z') {
        return None;
    }
    let frac_ok = b.len() == 20
        || (b[19] == b'.' && b[20..b.len() - 1].iter().all(u8::is_ascii_digit) && b.len() > 21);
    let t = stamp(&s);
    (frac_ok && !t.is_empty()).then_some(t)
}

fn slug_ok(s: &str) -> bool {
    !s.is_empty() && slugify(s) == s
}

fn statuses_of(table: &str) -> &'static [&'static str] {
    if table == "posts" {
        &["draft", "published", "archived"]
    } else {
        &["draft", "published"]
    }
}

fn meta_columns(table: &str) -> &'static [&'static str] {
    match table {
        "posts" => &["author", "cover_image"],
        "pages" => &["show_in_nav"],
        "services" => &[
            "icon",
            "price_from_cents",
            "stage",
            "action_label",
            "action_href",
            "secondary_action_label",
            "secondary_action_href",
        ],
        "cases" => &["client", "cover_image", "service_id", "completed_on"],
        _ => &[],
    }
}

impl ManagedState {
    /// Appends a revision (a snapshot after the write, or before a delete).
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn revise(
        &self,
        resource: &str,
        record_id: &str,
        kind: &str,
        version: i64,
        snapshot: &impl Serialize,
        who: &Actor,
        reason: &str,
    ) -> laravel::Result<()> {
        let raw = serde_json::to_string(snapshot).unwrap_or_else(|_| "{}".into());
        db::table(REVISIONS)
            .insert(
                Values::new()
                    .set("id", new_id())
                    .set("resource", resource.to_owned())
                    .set("record_id", record_id.to_owned())
                    .set("kind", kind.to_owned())
                    .set("version", version)
                    .set("snapshot", raw)
                    .set("author_id", who.id.clone())
                    .set("source", who.source.clone())
                    .set("reason", reason.to_owned())
                    .set("created_at", now()),
            )
            .await?;
        Ok(())
    }

    /// The version a strict write names: the body's `version`, else `If-Match`.
    fn wanted(input: &Map<String, Value>, if_match: i64) -> i64 {
        input.get("version").and_then(whole).unwrap_or(if_match)
    }

    /// A strict-mode check of the version a write names (409 with the diff). Never fails in the
    /// default last-write-wins mode.
    fn conflict(
        &self,
        current: &impl Serialize,
        current_version: i64,
        input: &Map<String, Value>,
        if_match: i64,
    ) -> Result<(), Refused> {
        if !self.strict {
            return Ok(());
        }
        let want = Self::wanted(input, if_match);
        if want == 0 || want == current_version {
            return Ok(());
        }
        let cur = serde_json::to_value(current).unwrap_or(Value::Null);
        let mut diff = Map::new();
        for (k, yours) in input {
            if k != "version" && cur.get(k) != Some(yours) {
                diff.insert(
                    k.clone(),
                    json!({"yours": yours, "current": cur.get(k).cloned().unwrap_or(Value::Null)}),
                );
            }
        }
        Err(Box::new(Problem {
            status: 409,
            code: "conflict",
            message: format!(
                "version {want} is stale: the record is at version {current_version}; read it again, merge and retry"
            ),
            field: String::new(),
            details: Some(json!({
                "current_version": current_version,
                "your_version": want,
                "diff": diff,
                "current": cur,
            })),
        }))
    }

    /// `slug`, or `slug-2`, `slug-3`, ... when another row of `table` has it.
    async fn unique_slug(table: &str, slug: &str, id: &str) -> laravel::Result<Option<String>> {
        let base = if slug.is_empty() { "entry" } else { slug };
        for i in 1..1000 {
            let attempt = if i == 1 {
                base.to_owned()
            } else {
                format!("{base}-{i}")
            };
            let mut q = db::table(table).filter(col("slug").eq(attempt.clone()));
            if !id.is_empty() {
                q = q.filter(col("id").ne(id.to_owned()));
            }
            if q.count().await? == 0 {
                return Ok(Some(attempt));
            }
        }
        Ok(None)
    }

    /// Maps a contract entry body (only the fields it has) onto the table's columns.
    async fn entry_fields(
        &self,
        src: &Source,
        input: &Map<String, Value>,
    ) -> laravel::Result<Result<Fields, Refused>> {
        let mut v = Fields::new();
        for k in input.keys() {
            match k.as_str() {
                "id" | "kind" | "locale" | "version" | "visibility" | "created_at"
                | "updated_at" | "format" | "title" | "slug" | "status" | "content" | "excerpt"
                | "published_at" | "pinned" | "order" | "terms" | "metadata" => {}
                _ => refuse!(Problem::invalid(k, format!("unknown field {k}"))),
            }
        }
        if let Some(l) = input.get("locale").and_then(Value::as_str)
            && l != self.locale
        {
            refuse!(Problem::invalid(
                "locale",
                format!("this site has one locale: {}", self.locale)
            ));
        }
        if let Some(vis) = input.get("visibility").and_then(Value::as_str)
            && vis != "public"
        {
            refuse!(Problem::invalid(
                "visibility",
                "only public entries are supported"
            ));
        }
        if let Some(f) = input.get("format").and_then(Value::as_str)
            && f != "markdown"
        {
            refuse!(Problem::invalid("format", "content is Markdown"));
        }
        if let Some(x) = input.get("title") {
            let s = x.as_str().map(str::trim).unwrap_or_default();
            if s.is_empty() {
                refuse!(Problem::invalid(
                    "title",
                    "title must be a non-empty string"
                ));
            }
            v.insert("title", Cell::Text(s.to_owned()));
        }
        if let Some(x) = input.get("slug") {
            match x.as_str() {
                Some(s) if slug_ok(s) => v.insert("slug", Cell::Text(s.to_owned())),
                _ => refuse!(Problem::invalid(
                    "slug",
                    "slug must be lowercase ASCII words joined by dashes"
                )),
            };
        }
        if let Some(x) = input.get("status") {
            let s = x.as_str().unwrap_or_default();
            if !statuses_of(src.table).contains(&s) {
                refuse!(Problem::invalid(
                    "status",
                    format!(
                        "status must be one of {}",
                        statuses_of(src.table).join(", ")
                    )
                ));
            }
            v.insert("status", Cell::Text(s.to_owned()));
        }
        if let Some(x) = input.get("content") {
            let Some(s) = x.as_str() else {
                refuse!(Problem::invalid(
                    "content",
                    "content must be a Markdown string"
                ));
            };
            // Trimmed like the admin form trims every text field, so a save from either side keeps the same bytes.
            v.insert("body_md", Cell::Text(s.trim().to_owned()));
        }
        if let Some(x) = input.get("excerpt") {
            match x.as_str() {
                Some(s) if !src.summary.is_empty() => {
                    v.insert(summary_column(src), Cell::Text(s.trim().to_owned()));
                }
                _ => refuse!(Problem::invalid("excerpt", "this kind has no excerpt")),
            }
        }
        if let Some(x) = input.get("published_at") {
            match time_text(x) {
                Some(s) if src.table == "posts" => {
                    v.insert("published_at", null_if_empty(&s));
                }
                _ => refuse!(Problem::invalid(
                    "published_at",
                    "published_at is an RFC 3339 UTC time on posts"
                )),
            }
        }
        if let Some(x) = input.get("pinned") {
            match bit(x) {
                Some(n) if src.table == "posts" => {
                    v.insert("featured", Cell::Int(n));
                }
                _ => refuse!(Problem::invalid("pinned", "pinned is a boolean on posts")),
            }
        }
        if let Some(x) = input.get("order") {
            match whole(x) {
                Some(n) if src.table == "pages" || src.table == "services" => {
                    v.insert("position", Cell::Int(n));
                }
                _ => refuse!(Problem::invalid(
                    "order",
                    "order is an integer on pages and services"
                )),
            }
        }
        if let Some(x) = input.get("terms") {
            if src.table != "posts" {
                refuse!(Problem::invalid("terms", "only posts have terms"));
            }
            let Some(refs) = x.as_array() else {
                refuse!(Problem::invalid(
                    "terms",
                    "terms is a list of {taxonomy, term_id}"
                ));
            };
            let (mut category, mut tags) = (String::new(), Vec::<String>::new());
            for r in refs {
                let tx = r
                    .get("taxonomy")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let tid = r.get("term_id").and_then(Value::as_str).unwrap_or_default();
                let Some((_, table, _)) = TAXONOMIES.iter().find(|(id, _, _)| *id == tx) else {
                    refuse!(Problem::invalid(
                        "terms",
                        "a term is {taxonomy: category|tag, term_id}"
                    ));
                };
                if tid.is_empty() {
                    refuse!(Problem::invalid(
                        "terms",
                        "a term is {taxonomy: category|tag, term_id}"
                    ));
                }
                if db::table(*table)
                    .filter(col("id").eq(tid.to_owned()))
                    .count()
                    .await?
                    == 0
                {
                    refuse!(Problem::invalid("terms", format!("no {tx} {tid}")));
                }
                if tx == "category" {
                    if !category.is_empty() {
                        refuse!(Problem::invalid("terms", "a post has one category"));
                    }
                    category = tid.to_owned();
                } else if !tags.iter().any(|t| t == tid) {
                    tags.push(tid.to_owned());
                }
            }
            v.insert("category_id", null_if_empty(&category));
            v.insert(
                "tag_ids",
                Cell::Text(serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into())),
            );
        }
        if let Some(x) = input.get("metadata") {
            let Some(m) = x.as_object() else {
                refuse!(Problem::invalid("metadata", "metadata is {key: {value}}"));
            };
            for (k, mv) in m {
                if k == "url" {
                    continue;
                }
                let Some(col_name) = meta_columns(src.table).iter().find(|c| **c == k) else {
                    refuse!(Problem::invalid(
                        &format!("metadata.{k}"),
                        format!("unknown metadata key {k}")
                    ));
                };
                let val = mv
                    .as_object()
                    .and_then(|o| o.get("value"))
                    .unwrap_or(mv)
                    .clone();
                let field = format!("metadata.{k}");
                match *col_name {
                    "show_in_nav" => match bit(&val) {
                        Some(n) => {
                            v.insert("show_in_nav", Cell::Int(n));
                        }
                        None => refuse!(Problem::invalid(&field, format!("{k} is a boolean"))),
                    },
                    "price_from_cents" => match &val {
                        Value::Null => {
                            v.insert("price_from_cents", Cell::Null);
                        }
                        other => match whole(other) {
                            Some(n) => {
                                v.insert("price_from_cents", Cell::Int(n));
                            }
                            None => refuse!(Problem::invalid(&field, format!("{k} is an integer"))),
                        },
                    },
                    name => match &val {
                        Value::Null => {
                            v.insert(name_static(name), Cell::Null);
                        }
                        Value::String(s) => {
                            let s = s.trim();
                            if name.ends_with("_href") && !s.is_empty() && !href_ok(s) {
                                refuse!(Problem::invalid(
                                    &field,
                                    format!(
                                        "{k} must be a path on this site (/...) or an http(s) URL"
                                    )
                                ));
                            }
                            if (name.ends_with("_label") || name == "stage")
                                && s.chars().count() > 80
                            {
                                refuse!(Problem::invalid(
                                    &field,
                                    format!("{k} is at most 80 characters")
                                ));
                            }
                            v.insert(name_static(name), null_if_empty(s));
                        }
                        _ => refuse!(Problem::invalid(&field, format!("{k} is a string"))),
                    },
                }
            }
        }
        Ok(Ok(v))
    }

    fn source_of_kind(&self, kind: &str) -> Option<&'static Source> {
        self.sources().find(|s| s.kind == kind)
    }

    /// Stores a new entry of `input.kind` (post, page, service or case).
    pub(crate) async fn create_entry(
        &self,
        who: &Actor,
        input: &Map<String, Value>,
    ) -> Done<Entry> {
        let kind = input
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let Some(src) = self.source_of_kind(kind) else {
            refuse!(Problem::invalid(
                "kind",
                "kind must be one of the site's writable entry kinds (see the manifest)"
            ));
        };
        if !has_table(src.table).await {
            refuse!(Problem::invalid("kind", "this site has no such table"));
        }
        if input
            .get("title")
            .and_then(Value::as_str)
            .is_none_or(|t| t.trim().is_empty())
        {
            refuse!(Problem::invalid("title", "title is required"));
        }
        let mut fields = check!(self.entry_fields(src, input).await?);
        db::transaction(async |_tx| {
            let given = match fields.get("slug") {
                Some(Cell::Text(s)) => s.clone(),
                _ => String::new(),
            };
            let title = match fields.get("title") {
                Some(Cell::Text(s)) => s.clone(),
                _ => String::new(),
            };
            let wanted = if given.is_empty() {
                slugify(&title)
            } else {
                given
            };
            let Some(slug) = Self::unique_slug(src.table, &wanted, "").await? else {
                refuse!(Problem::invalid("slug", "no free slug"));
            };
            let stamp = now();
            let id = new_id();
            fields.insert("slug", Cell::Text(slug));
            fields.insert("created_at", Cell::Text(stamp.clone()));
            fields.insert("updated_at", Cell::Text(stamp.clone()));
            fields.insert("version", Cell::Int(1));
            fields
                .entry("status")
                .or_insert_with(|| Cell::Text("draft".into()));
            if src.table == "posts"
                && fields.get("status") == Some(&Cell::Text("published".into()))
                && !fields.contains_key("published_at")
            {
                fields.insert("published_at", Cell::Text(stamp));
            }
            let mut values = values_of(&fields);
            values = values.set("id", id.clone());
            db::table(src.table).insert(values).await?;
            let row: Option<Row> = db::table(src.table)
                .filter(col("id").eq(id.clone()))
                .first()
                .await?;
            let Some(row) = row else {
                refuse!(Problem::not_found());
            };
            let entry = self.entry_of(src, &row.0);
            self.revise(
                "entry",
                &id,
                src.kind,
                entry.version,
                &entry,
                who,
                "created",
            )
            .await?;
            Ok(Ok(entry))
        })
        .await
    }

    /// Changes the fields `input` carries (the others stay), bumps the version, keeps a revision.
    pub(crate) async fn update_entry(
        &self,
        who: &Actor,
        id: &str,
        input: &Map<String, Value>,
        if_match: i64,
    ) -> Done<Entry> {
        db::transaction(async |_tx| {
            for src in self.sources() {
                if !has_table(src.table).await {
                    continue;
                }
                let row: Option<Row> = db::table(src.table)
                    .filter(col("id").eq(id.to_owned()))
                    .lock_for_update()
                    .first()
                    .await?;
                let Some(row) = row else { continue };
                let current = self.entry_of(src, &row.0);
                if let Some(k) = input.get("kind").and_then(Value::as_str)
                    && k != src.kind
                {
                    refuse!(Problem::invalid(
                        "kind",
                        "the kind of an entry cannot change"
                    ));
                }
                check!(self.conflict(&current, current.version, input, if_match));
                let mut fields = check!(self.entry_fields(src, input).await?);
                if let Some(Cell::Text(s)) = fields.get("slug")
                    && db::table(src.table)
                        .filter(col("slug").eq(s.clone()) & col("id").ne(id.to_owned()))
                        .count()
                        .await?
                        > 0
                {
                    refuse!(Problem::invalid(
                        "slug",
                        format!("another entry has the slug {s}")
                    ));
                }
                if src.table == "posts"
                    && fields.get("status") == Some(&Cell::Text("published".into()))
                    && text(&row.0, "published_at").is_empty()
                    && !fields.contains_key("published_at")
                {
                    fields.insert("published_at", Cell::Text(now()));
                }
                fields.insert("updated_at", Cell::Text(now()));
                fields.insert("version", Cell::Int(current.version + 1));
                db::table(src.table)
                    .filter(col("id").eq(id.to_owned()))
                    .update(values_of(&fields))
                    .await?;
                let row: Option<Row> = db::table(src.table)
                    .filter(col("id").eq(id.to_owned()))
                    .first()
                    .await?;
                let Some(row) = row else {
                    refuse!(Problem::not_found());
                };
                let entry = self.entry_of(src, &row.0);
                self.revise("entry", id, src.kind, entry.version, &entry, who, "updated")
                    .await?;
                return Ok(Ok(entry));
            }
            Ok(Err(Problem::not_found()))
        })
        .await
    }

    /// Removes an entry; its last snapshot stays in the revisions.
    pub(crate) async fn delete_entry(&self, who: &Actor, id: &str, if_match: i64) -> Done<()> {
        db::transaction(async |_tx| {
            for src in self.sources() {
                if !has_table(src.table).await {
                    continue;
                }
                let row: Option<Row> = db::table(src.table)
                    .filter(col("id").eq(id.to_owned()))
                    .lock_for_update()
                    .first()
                    .await?;
                let Some(row) = row else { continue };
                let current = self.entry_of(src, &row.0);
                check!(self.conflict(&current, current.version, &Map::new(), if_match));
                self.revise(
                    "entry",
                    id,
                    src.kind,
                    current.version + 1,
                    &current,
                    who,
                    "deleted",
                )
                .await?;
                db::table(src.table)
                    .filter(col("id").eq(id.to_owned()))
                    .delete()
                    .await?;
                return Ok(Ok(()));
            }
            Ok(Err(Problem::not_found()))
        })
        .await
    }

    // Terms.

    fn term_table(taxonomy: &str) -> Option<&'static str> {
        TAXONOMIES
            .iter()
            .find(|(id, _, _)| *id == taxonomy)
            .map(|(_, table, _)| *table)
    }

    fn term_fields(input: &Map<String, Value>) -> Result<Fields, Refused> {
        let mut v = Fields::new();
        for (k, x) in input {
            match k.as_str() {
                "id" | "locale" | "taxonomy_id" | "version" | "created_at" | "updated_at" => {}
                "name" => match x.as_str().map(str::trim) {
                    Some(s) if !s.is_empty() => {
                        v.insert("name", Cell::Text(s.to_owned()));
                    }
                    _ => return Err(Problem::invalid("name", "name must be a non-empty string")),
                },
                "slug" => match x.as_str() {
                    Some(s) if slug_ok(s) => {
                        v.insert("slug", Cell::Text(s.to_owned()));
                    }
                    _ => {
                        return Err(Problem::invalid(
                            "slug",
                            "slug must be lowercase ASCII words joined by dashes",
                        ));
                    }
                },
                "description" => match x.as_str() {
                    Some(s) => {
                        v.insert("description", null_if_empty(s));
                    }
                    None => return Err(Problem::invalid("description", "description is a string")),
                },
                _ => return Err(Problem::invalid(k, format!("unknown field {k}"))),
            }
        }
        Ok(v)
    }

    async fn term(&self, id: &str) -> laravel::Result<Option<Term>> {
        Ok(self.terms_of("", id).await?.into_iter().next())
    }

    pub(crate) async fn create_term(&self, who: &Actor, input: &Map<String, Value>) -> Done<Term> {
        let tx = input
            .get("taxonomy_id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let table = Self::term_table(tx).filter(|_| self.has_blog());
        let Some(table) = table else {
            refuse!(Problem::invalid(
                "taxonomy_id",
                "taxonomy_id must be category or tag"
            ));
        };
        if !has_table(table).await {
            refuse!(Problem::invalid(
                "taxonomy_id",
                "taxonomy_id must be category or tag"
            ));
        }
        if input
            .get("name")
            .and_then(Value::as_str)
            .is_none_or(|n| n.trim().is_empty())
        {
            refuse!(Problem::invalid("name", "name is required"));
        }
        let mut fields = check!(Self::term_fields(input));
        db::transaction(async |_tx| {
            let given = match fields.get("slug") {
                Some(Cell::Text(s)) => s.clone(),
                _ => String::new(),
            };
            let name = match fields.get("name") {
                Some(Cell::Text(s)) => s.clone(),
                _ => String::new(),
            };
            let wanted = if given.is_empty() {
                slugify(&name)
            } else {
                given
            };
            let Some(slug) = Self::unique_slug(table, &wanted, "").await? else {
                refuse!(Problem::invalid("slug", "no free slug"));
            };
            let stamp = now();
            let id = new_id();
            fields.insert("slug", Cell::Text(slug));
            fields.insert("created_at", Cell::Text(stamp.clone()));
            fields.insert("updated_at", Cell::Text(stamp));
            fields.insert("version", Cell::Int(1));
            if table == "tags" {
                fields.remove("description");
            }
            db::table(table)
                .insert(values_of(&fields).set("id", id.clone()))
                .await?;
            let Some(term) = self.term(&id).await? else {
                refuse!(Problem::not_found());
            };
            self.revise("term", &id, tx, term.version, &term, who, "created")
                .await?;
            Ok(Ok(term))
        })
        .await
    }

    pub(crate) async fn update_term(
        &self,
        who: &Actor,
        id: &str,
        input: &Map<String, Value>,
        if_match: i64,
    ) -> Done<Term> {
        db::transaction(async |_tx| {
            let Some(current) = self.term(id).await? else {
                refuse!(Problem::not_found());
            };
            check!(self.conflict(&current, current.version, input, if_match));
            let mut fields = check!(Self::term_fields(input));
            let Some(table) = Self::term_table(&current.taxonomy_id) else {
                refuse!(Problem::not_found());
            };
            // Lock the row for the version bump.
            let _locked: Option<Row> = db::table(table)
                .filter(col("id").eq(id.to_owned()))
                .lock_for_update()
                .first()
                .await?;
            if table == "tags" {
                fields.remove("description");
            }
            if let Some(Cell::Text(s)) = fields.get("slug")
                && db::table(table)
                    .filter(col("slug").eq(s.clone()) & col("id").ne(id.to_owned()))
                    .count()
                    .await?
                    > 0
            {
                refuse!(Problem::invalid(
                    "slug",
                    format!("another term has the slug {s}")
                ));
            }
            fields.insert("updated_at", Cell::Text(now()));
            fields.insert("version", Cell::Int(current.version + 1));
            db::table(table)
                .filter(col("id").eq(id.to_owned()))
                .update(values_of(&fields))
                .await?;
            let Some(term) = self.term(id).await? else {
                refuse!(Problem::not_found());
            };
            self.revise(
                "term",
                id,
                &current.taxonomy_id,
                term.version,
                &term,
                who,
                "updated",
            )
            .await?;
            Ok(Ok(term))
        })
        .await
    }

    pub(crate) async fn delete_term(&self, who: &Actor, id: &str) -> Done<()> {
        db::transaction(async |_tx| {
            let Some(current) = self.term(id).await? else {
                refuse!(Problem::not_found());
            };
            let Some(table) = Self::term_table(&current.taxonomy_id) else {
                refuse!(Problem::not_found());
            };
            self.revise(
                "term",
                id,
                &current.taxonomy_id,
                current.version + 1,
                &current,
                who,
                "deleted",
            )
            .await?;
            db::table(table)
                .filter(col("id").eq(id.to_owned()))
                .delete()
                .await?;
            Ok(Ok(()))
        })
        .await
    }

    // Comments: moderation (status) and content.

    pub(crate) async fn update_comment(
        &self,
        who: &Actor,
        id: &str,
        input: &Map<String, Value>,
    ) -> Done<Comment> {
        db::transaction(async |_tx| {
            let all = self.comments_of(true, "", id, "").await?;
            let Some(current) = all.into_iter().next() else {
                refuse!(Problem::not_found());
            };
            let mut fields = Fields::new();
            for (k, x) in input {
                match k.as_str() {
                    "id" | "entry_id" | "locale" | "version" | "created_at" | "updated_at"
                    | "author_name" => {}
                    "status" => {
                        let s = x.as_str().unwrap_or_default();
                        if !["approved", "hold", "spam"].contains(&s) {
                            refuse!(Problem::invalid(
                                "status",
                                "status must be approved, hold or spam"
                            ));
                        }
                        fields.insert(
                            "status",
                            Cell::Text(crate::adapter::starter_comment_status(s).to_owned()),
                        );
                    }
                    "content" => match x.as_str() {
                        Some(s) if !s.trim().is_empty() => {
                            fields.insert("body", Cell::Text(s.to_owned()));
                        }
                        _ => refuse!(Problem::invalid(
                            "content",
                            "content must be a non-empty string"
                        )),
                    },
                    _ => refuse!(Problem::invalid(k, format!("unknown field {k}"))),
                }
            }
            fields.insert("updated_at", Cell::Text(now()));
            fields.insert("version", Cell::Int(current.version + 1));
            db::table("comments")
                .filter(col("id").eq(id.to_owned()))
                .update(values_of(&fields))
                .await?;
            let Some(out) = self.comments_of(true, "", id, "").await?.into_iter().next() else {
                refuse!(Problem::not_found());
            };
            self.revise("comment", id, "comment", out.version, &out, who, "updated")
                .await?;
            Ok(Ok(out))
        })
        .await
    }

    /// Adds a comment as the site owner (a token holder): approved at once. The checks are the
    /// public form's (author name up to 80 characters, text of 2 to 2000), on a post that exists;
    /// the text is stored trimmed and rendered escaped, as every comment is.
    pub(crate) async fn create_comment(
        &self,
        who: &Actor,
        input: &Map<String, Value>,
    ) -> Done<Comment> {
        if !has_table("comments").await || !has_table("posts").await {
            return Ok(Err(Problem::invalid(
                "entry_id",
                "this site has no comments",
            )));
        }
        for k in input.keys() {
            if !["entry_id", "content", "author_name"].contains(&k.as_str()) {
                return Ok(Err(Problem::invalid(k, format!("unknown field {k}"))));
            }
        }
        let text_of = |k: &str| {
            input
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let entry_id = text_of("entry_id");
        let content = text_of("content");
        let n = content.chars().count();
        if input.get("content").and_then(Value::as_str).is_none() || !(2..=2000).contains(&n) {
            return Ok(Err(Problem::invalid(
                "content",
                "content must be a string of 2 to 2000 characters",
            )));
        }
        let mut name = text_of("author_name");
        if name.is_empty() {
            name = self.site.name.clone();
        }
        if name.chars().count() > 80 {
            return Ok(Err(Problem::invalid(
                "author_name",
                "author_name is at most 80 characters",
            )));
        }
        db::transaction(async |_tx| {
            let post: Option<Row> = db::table("posts")
                .filter(col("id").eq(entry_id.clone()))
                .first()
                .await?;
            if post.is_none() {
                refuse!(Problem::invalid(
                    "entry_id",
                    "entry_id must be the id of a post"
                ));
            }
            let stamp = now();
            let id = new_id();
            db::table("comments")
                .insert(
                    Values::new()
                        .set("id", id.clone())
                        .set("post_id", entry_id.clone())
                        .set("author_name", name.clone())
                        .set("body", content.clone())
                        .set("status", "approved")
                        .set("created_at", stamp.clone())
                        .set("updated_at", stamp)
                        .set("version", 1),
                )
                .await?;
            let Some(out) = self
                .comments_of(true, "", &id, "")
                .await?
                .into_iter()
                .next()
            else {
                refuse!(Problem::not_found());
            };
            self.revise("comment", &id, "comment", out.version, &out, who, "created")
                .await?;
            Ok(Ok(out))
        })
        .await
    }

    pub(crate) async fn delete_comment(&self, who: &Actor, id: &str) -> Done<()> {
        db::transaction(async |_tx| {
            let Some(current) = self.comments_of(true, "", id, "").await?.into_iter().next() else {
                refuse!(Problem::not_found());
            };
            self.revise(
                "comment",
                id,
                "comment",
                current.version + 1,
                &current,
                who,
                "deleted",
            )
            .await?;
            db::table("comments")
                .filter(col("id").eq(id.to_owned()))
                .delete()
                .await?;
            Ok(Ok(()))
        })
        .await
    }

    // Settings: the description (the title is SITE_NAME, set on the server).

    pub(crate) async fn update_settings(
        &self,
        who: &Actor,
        input: &Map<String, Value>,
    ) -> Done<Settings> {
        db::transaction(async |_tx| {
            for (k, x) in input {
                match k.as_str() {
                    "id" | "locale" | "language" | "version" | "created_at" | "updated_at" => {}
                    "title" => {
                        if x.as_str().unwrap_or_default() != self.site.name {
                            refuse!(Problem::invalid(
                                "title",
                                "the title is the site name (SITE_NAME), set on the server"
                            ));
                        }
                    }
                    "description" => {
                        // The framework turns an empty string into null (ConvertEmptyStringsToNull):
                        // null clears the description, as "" does on the Go starter.
                        let Some(s) = (if x.is_null() { Some("") } else { x.as_str() }) else {
                            refuse!(Problem::invalid("description", "description is a string"));
                        };
                        if !has_table("settings").await {
                            refuse!(Problem::invalid(
                                "description",
                                "this site has no settings table"
                            ));
                        }
                        let row: Option<Row> = db::table("settings")
                            .filter(col("name").eq("description"))
                            .lock_for_update()
                            .first()
                            .await?;
                        let stamp = now();
                        match row {
                            None => {
                                db::table("settings")
                                    .insert(
                                        Values::new()
                                            .set("id", new_id())
                                            .set("name", "description")
                                            .set("value", s.to_owned())
                                            .set("created_at", stamp.clone())
                                            .set("updated_at", stamp)
                                            .set("version", 1_i64),
                                    )
                                    .await?;
                            }
                            Some(r) => {
                                db::table("settings")
                                    .filter(col("id").eq(text(&r.0, "id")))
                                    .update(
                                        Values::new()
                                            .set("value", s.to_owned())
                                            .set("updated_at", stamp)
                                            .set("version", version_of(&r.0) + 1),
                                    )
                                    .await?;
                            }
                        }
                    }
                    _ => refuse!(Problem::invalid(k, format!("unknown field {k}"))),
                }
            }
            let out = self.settings().await?;
            self.revise(
                "settings",
                "site",
                "settings",
                out.version,
                &out,
                who,
                "updated",
            )
            .await?;
            Ok(Ok(out))
        })
        .await
    }

    // Menus: the primary menu is the published pages with show_in_nav, by position.

    pub(crate) async fn update_menu(
        &self,
        who: &Actor,
        id: &str,
        input: &Map<String, Value>,
    ) -> Done<Menu> {
        if id != "primary" {
            refuse!(Problem::not_found());
        }
        let items = input.get("items").and_then(Value::as_array);
        let (Some(items), true) = (items, self.site.kinds.contains(&"page")) else {
            refuse!(Problem::invalid(
                "items",
                "items is a list of {target: {kind: page, id}}"
            ));
        };
        let mut ids: Vec<String> = Vec::new();
        for it in items {
            let t = it.get("target");
            let kind = t
                .and_then(|t| t.get("kind"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let pid = t
                .and_then(|t| t.get("id"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            if kind != "page" || pid.is_empty() {
                refuse!(Problem::invalid(
                    "items",
                    "the primary menu lists pages: {target: {kind: page, id}}"
                ));
            }
            ids.push(pid.to_owned());
        }
        db::transaction(async |_tx| {
            let pages: Vec<Row> = db::table("pages").get().await?;
            for pid in &ids {
                if !pages.iter().any(|p| text(&p.0, "id") == *pid) {
                    refuse!(Problem::invalid("items", format!("no page {pid}")));
                }
            }
            for p in &pages {
                let pid = text(&p.0, "id");
                let nav = int(&p.0, "show_in_nav").unwrap_or(0);
                let mut v = Fields::new();
                if let Some(pos) = ids.iter().position(|i| *i == pid) {
                    v.insert("show_in_nav", Cell::Int(1));
                    v.insert("position", Cell::Int(i64::try_from(pos).unwrap_or(0)));
                } else if nav != 0 {
                    v.insert("show_in_nav", Cell::Int(0));
                }
                if v.is_empty() {
                    continue;
                }
                v.insert("version", Cell::Int(version_of(&p.0) + 1));
                v.insert("updated_at", Cell::Text(now()));
                db::table("pages")
                    .filter(col("id").eq(pid))
                    .update(values_of(&v))
                    .await?;
            }
            let out = self.primary_menu().await?;
            self.revise("menu", "primary", "menu", 1, &out, who, "updated")
                .await?;
            Ok(Ok(out))
        })
        .await
    }
}

/// The excerpt column of a source (a static name for [`Fields`]).
fn summary_column(src: &Source) -> &'static str {
    match src.summary {
        "excerpt" => "excerpt",
        _ => "summary",
    }
}

/// A path on this site (`/...`, not `//host`) or an absolute http(s) URL with a host.
pub(crate) fn href_ok(s: &str) -> bool {
    if s.chars().any(|c| c.is_whitespace() || c == '\\') {
        return false;
    }
    if let Some(rest) = s.strip_prefix('/') {
        return !rest.starts_with('/');
    }
    let lower = s.to_ascii_lowercase();
    ["http://", "https://"].iter().any(|p| {
        lower
            .strip_prefix(p)
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .is_some_and(|host| !host.is_empty() && !host.starts_with('@'))
    })
}

/// The metadata column names are the keys of [`meta_columns`]; [`Fields`] wants `'static` ones.
fn name_static(name: &str) -> &'static str {
    for table in ["posts", "pages", "services", "cases"] {
        if let Some(c) = meta_columns(table).iter().find(|c| **c == name) {
            return c;
        }
    }
    "unknown"
}
