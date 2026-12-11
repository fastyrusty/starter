//! The contract records (Codex v0.4.0) and how the starter's tables map to them. The tables stay
//! the storage: posts, pages, services, cases and runtime content records are entries,
//! categories and tags are terms, comments are comments, the pages shown in the navigation are
//! the primary menu and `SITE_NAME` is the settings title. Optional fields are omitted when the
//! starter has no value. Sites are small; lists are merged and paged in memory.

use std::collections::{BTreeMap, HashSet};

use admin::Row;
use admin::values::Record;
use laravel::db::{self, Builder, col};
use serde::Serialize;
use serde_json::Value;

use crate::ManagedState;

/// One typed metadata value.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Meta {
    pub value: Value,
}

/// Ties an entry to a term.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TermRef {
    pub taxonomy: String,
    pub term_id: String,
}

/// `entry.schema.json`.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub id: String,
    pub locale: String,
    pub kind: String,
    pub status: String,
    pub visibility: String,
    pub slug: String,
    pub title: String,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub format: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub excerpt: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<TermRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub published_at: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, Meta>,
}

/// `term.schema.json`.
#[derive(Clone, Debug, Serialize)]
pub struct Term {
    pub id: String,
    pub locale: String,
    pub taxonomy_id: String,
    pub name: String,
    pub slug: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// `taxonomy.schema.json` (definition + terms).
#[derive(Clone, Debug, Serialize)]
pub struct TaxonomyDefinition {
    pub id: String,
    pub locale: String,
    pub label: String,
    pub mode: String,
    pub assigned_to_kinds: Vec<String>,
    pub public: bool,
    pub version: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Taxonomy {
    pub definition: TaxonomyDefinition,
    pub terms: Vec<Term>,
}

/// `comment.schema.json`.
#[derive(Clone, Debug, Serialize)]
pub struct Comment {
    pub id: String,
    pub entry_id: String,
    pub content: String,
    pub status: String,
    pub locale: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author_name: String,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct MenuTarget {
    pub kind: String,
    pub id: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub url: String,
    pub order: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<MenuTarget>,
}

/// `menu.schema.json`.
#[derive(Clone, Debug, Serialize)]
pub struct Menu {
    pub id: String,
    pub location: String,
    pub locale: String,
    pub items: Vec<MenuItem>,
}

/// `settings.schema.json` (the public part).
#[derive(Clone, Debug, Serialize)]
pub struct Settings {
    pub id: String,
    pub locale: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub language: String,
    pub version: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// The envelope of every list endpoint.
#[derive(Clone, Debug, Serialize)]
pub struct List<T> {
    pub data: Vec<T>,
    pub page: usize,
    pub per_page: usize,
    pub total: usize,
}

pub(crate) const DEFAULT_PER_PAGE: usize = 50;
pub(crate) const MAX_PER_PAGE: usize = 100;
pub(crate) const PUBLISHED: &str = "published";
pub(crate) const PUBLIC: &str = "public";
const EPOCH: &str = "1970-01-01T00:00:00Z";

/// A list page: `page` from 1, `per_page` at most [`MAX_PER_PAGE`].
pub(crate) fn page_of<T: Clone>(page: usize, per_page: usize, all: &[T]) -> List<T> {
    let page = page.max(1);
    let per = if per_page == 0 {
        DEFAULT_PER_PAGE
    } else {
        per_page.min(MAX_PER_PAGE)
    };
    let start = ((page - 1).saturating_mul(per)).min(all.len());
    let end = (start + per).min(all.len());
    List {
        data: all[start..end].to_vec(),
        page,
        per_page: per,
        total: all.len(),
    }
}

/// A column as text (numbers as their digits, null as "").
pub(crate) fn text(rec: &Record, key: &str) -> String {
    match rec.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

pub(crate) fn int(rec: &Record, key: &str) -> Option<i64> {
    match rec.get(key) {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
}

fn or<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.is_empty() { b } else { a }
}

/// A stored timestamp as RFC 3339 UTC ("" when it is empty or not a time).
pub(crate) fn stamp(value: &str) -> String {
    let s = value.trim();
    let b = s.as_bytes();
    let digits =
        |r: std::ops::Range<usize>| b.get(r).is_some_and(|d| d.iter().all(u8::is_ascii_digit));
    if b.len() < 10
        || !digits(0..4)
        || b[4] != b'-'
        || !digits(5..7)
        || b[7] != b'-'
        || !digits(8..10)
    {
        return String::new();
    }
    if b.len() == 10 {
        return format!("{s}T00:00:00Z");
    }
    if b.len() >= 19
        && (b[10] == b'T' || b[10] == b' ')
        && digits(11..13)
        && digits(14..16)
        && digits(17..19)
    {
        return format!("{}T{}Z", &s[..10], &s[11..19]);
    }
    String::new()
}

pub(crate) fn stamps(rec: &Record) -> (String, String) {
    let created = or(&stamp(&text(rec, "created_at")), EPOCH).to_owned();
    let updated = or(&stamp(&text(rec, "updated_at")), &created).to_owned();
    (created, updated)
}

/// The row's version column (1 before a writes migration adds it).
pub(crate) fn version_of(rec: &Record) -> i64 {
    int(rec, "version").filter(|n| *n > 0).unwrap_or(1)
}

/// The contract status of a row (a status the contract does not know reads as draft).
fn entry_status(rec: &Record) -> String {
    let s = text(rec, "status");
    match s.as_str() {
        "draft" | "pending" | "scheduled" | "published" | "archived" | "trashed" => s,
        _ => "draft".into(),
    }
}

/// Maps a starter comment status to the contract (pending is hold) and back.
pub(crate) fn comment_status(starter: &str) -> &'static str {
    match starter {
        "approved" => "approved",
        "spam" => "spam",
        "trash" => "trash",
        _ => "hold",
    }
}

pub(crate) fn starter_comment_status(contract: &str) -> &str {
    if contract == "hold" {
        "pending"
    } else {
        contract
    }
}

/// One starter table served as entries of one kind.
pub(crate) struct Source {
    pub(crate) table: &'static str,
    pub(crate) kind: &'static str,
    pub(crate) url: &'static str,
    /// The column that becomes the excerpt ("" = none).
    pub(crate) summary: &'static str,
}

pub(crate) const SOURCES: &[Source] = &[
    Source {
        table: "pages",
        kind: "page",
        url: "/p/",
        summary: "",
    },
    Source {
        table: "posts",
        kind: "post",
        url: "/posts/",
        summary: "excerpt",
    },
    Source {
        table: "services",
        kind: "service",
        url: "/services/",
        summary: "summary",
    },
    Source {
        table: "cases",
        kind: "case",
        url: "/cases/",
        summary: "summary",
    },
];

/// The label of a built-in kind.
pub(crate) fn kind_label(kind: &str) -> Option<&'static str> {
    match kind {
        "page" => Some("Pages"),
        "post" => Some("Posts"),
        "service" => Some("Services"),
        "case" => Some("Cases"),
        _ => None,
    }
}

fn kind_ok(slug: &str) -> bool {
    let b = slug.as_bytes();
    !b.is_empty()
        && b.len() <= 63
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_' || *c == b'-')
}

pub(crate) async fn has_table(table: &str) -> bool {
    match db::default_connection() {
        Ok(c) => c.schema().has_table(table).await.unwrap_or(false),
        Err(_) => false,
    }
}

/// Which entries a list or a lookup selects.
#[derive(Clone, Debug, Default)]
pub(crate) struct EntryFilter {
    pub kind: String,
    pub q: String,
    pub id: String,
    /// The reader has `entries:read` (every status); else published only.
    pub drafts: bool,
    /// Narrows to one contract status ("" = every status the reader may see).
    pub status: String,
}

impl EntryFilter {
    fn apply(&self, mut query: Builder) -> Builder {
        if !self.drafts {
            query = query.filter(col("status").eq(PUBLISHED));
        } else if !self.status.is_empty() {
            query = query.filter(col("status").eq(self.status.clone()));
        }
        if !self.id.is_empty() {
            query = query.filter(col("id").eq(self.id.clone()));
        }
        if !self.q.is_empty() {
            query = query.filter(col("title").contains(self.q.clone()));
        }
        query
    }
}

impl ManagedState {
    pub(crate) fn entry_of(&self, src: &Source, rec: &Record) -> Entry {
        let (created_at, updated_at) = stamps(rec);
        let id = text(rec, "id");
        let slug = or(&text(rec, "slug"), &id).to_owned();
        let mut metadata = BTreeMap::new();
        metadata.insert(
            "url".to_owned(),
            Meta {
                value: Value::from(format!("{}{slug}", src.url)),
            },
        );
        let mut e = Entry {
            id,
            locale: self.locale.clone(),
            kind: src.kind.to_owned(),
            status: entry_status(rec),
            visibility: PUBLIC.into(),
            slug,
            title: text(rec, "title"),
            version: version_of(rec),
            created_at,
            updated_at,
            content: Some(text(rec, "body_md")),
            format: "markdown".into(),
            excerpt: if src.summary.is_empty() {
                String::new()
            } else {
                text(rec, src.summary)
            },
            terms: Vec::new(),
            order: if rec.contains_key("position") {
                Some(int(rec, "position").unwrap_or(0))
            } else {
                None
            },
            pinned: None,
            published_at: String::new(),
            metadata,
        };
        let mut put = |k: &str, v: String| {
            if !v.is_empty() {
                e.metadata.insert(
                    k.to_owned(),
                    Meta {
                        value: Value::from(v),
                    },
                );
            }
        };
        match src.kind {
            "post" => {
                put("author", text(rec, "author"));
                put("cover_image", text(rec, "cover_image"));
                let category = text(rec, "category_id");
                if !category.is_empty() {
                    e.terms.push(TermRef {
                        taxonomy: "category".into(),
                        term_id: category,
                    });
                }
                for id in admin::values::ids_of(rec.get("tag_ids")) {
                    e.terms.push(TermRef {
                        taxonomy: "tag".into(),
                        term_id: id,
                    });
                }
                e.pinned = Some(int(rec, "featured").unwrap_or(0) != 0);
                e.published_at = stamp(&text(rec, "published_at"));
            }
            "page" => {
                let nav = int(rec, "show_in_nav").unwrap_or(0) != 0;
                e.metadata.insert(
                    "show_in_nav".into(),
                    Meta {
                        value: Value::from(nav),
                    },
                );
            }
            "service" => {
                put("icon", text(rec, "icon"));
                for k in [
                    "stage",
                    "action_label",
                    "action_href",
                    "secondary_action_label",
                    "secondary_action_href",
                ] {
                    put(k, text(rec, k));
                }
                if let Some(n) = int(rec, "price_from_cents") {
                    e.metadata.insert(
                        "price_from_cents".into(),
                        Meta {
                            value: Value::from(n),
                        },
                    );
                }
            }
            "case" => {
                for k in ["client", "cover_image", "service_id", "completed_on"] {
                    put(k, text(rec, k));
                }
            }
            _ => {}
        }
        e
    }

    pub(crate) fn sources(&self) -> impl Iterator<Item = &'static Source> + '_ {
        SOURCES.iter().filter(|s| self.site.kinds.contains(&s.kind))
    }

    /// The entries of every kind (or of `f.kind`) the filter selects.
    pub(crate) async fn entries_of(&self, f: &EntryFilter) -> laravel::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for src in self.sources() {
            if (!f.kind.is_empty() && f.kind != src.kind) || !has_table(src.table).await {
                continue;
            }
            let mut rows: Vec<Row> = f.apply(db::table(src.table)).get().await?;
            sort_rows(src.kind, &mut rows);
            out.extend(rows.iter().map(|r| self.entry_of(src, &r.0)));
        }
        out.extend(self.content_entries(f).await?);
        Ok(out)
    }

    /// The records of the runtime content types (kind = the type's slug). Only the fields the
    /// type declares are exposed, as the public `/c/{type}/{id}` page does.
    async fn content_entries(&self, f: &EntryFilter) -> laravel::Result<Vec<Entry>> {
        if !has_table("content_records").await || !has_table("content_types").await {
            return Ok(Vec::new());
        }
        let types: Vec<Row> = db::table("content_types")
            .order_by(col("slug").asc())
            .get()
            .await?;
        let mut out = Vec::new();
        for t in &types {
            let slug = text(&t.0, "slug");
            if !kind_ok(&slug)
                || (!f.kind.is_empty() && f.kind != slug)
                || kind_label(&slug).is_some()
            {
                continue;
            }
            let declared: HashSet<String> =
                serde_json::from_str::<Vec<Value>>(&text(&t.0, "fields_json"))
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|v| v.get("name").and_then(Value::as_str).map(str::to_owned))
                    .collect();
            let query =
                f.apply(db::table("content_records").filter(col("type_id").eq(text(&t.0, "id"))));
            let mut rows: Vec<Row> = query.get().await?;
            rows.sort_by(|a, b| {
                text(&b.0, "created_at")
                    .cmp(&text(&a.0, "created_at"))
                    .then(text(&a.0, "id").cmp(&text(&b.0, "id")))
            });
            out.extend(
                rows.iter()
                    .map(|r| self.record_entry(&slug, &declared, &r.0)),
            );
        }
        Ok(out)
    }

    /// A `content_records` row as an entry of the runtime kind `slug`: the declared fields of
    /// its JSON document become `metadata["field:<name>"]`.
    pub(crate) fn record_entry(
        &self,
        slug: &str,
        declared: &HashSet<String>,
        rec: &Record,
    ) -> Entry {
        let (created_at, updated_at) = stamps(rec);
        let id = text(rec, "id");
        let rslug = or(&text(rec, "slug"), &id).to_owned();
        let mut metadata = BTreeMap::new();
        metadata.insert(
            "url".to_owned(),
            Meta {
                value: Value::from(format!("/c/{slug}/{rslug}")),
            },
        );
        if let Ok(Value::Object(data)) = serde_json::from_str::<Value>(&text(rec, "data_json")) {
            for (k, v) in data {
                if declared.contains(&k) && !k.trim().is_empty() && !v.is_null() {
                    metadata.insert(format!("field:{k}"), Meta { value: v });
                }
            }
        }
        Entry {
            id,
            locale: self.locale.clone(),
            kind: slug.to_owned(),
            status: entry_status(rec),
            visibility: PUBLIC.into(),
            slug: rslug,
            title: text(rec, "title"),
            version: version_of(rec),
            created_at,
            updated_at,
            content: None,
            format: String::new(),
            excerpt: String::new(),
            terms: Vec::new(),
            order: None,
            pinned: None,
            published_at: String::new(),
            metadata,
        }
    }

    /// Whether the site has blog taxonomies.
    pub(crate) fn has_blog(&self) -> bool {
        self.site.kinds.contains(&"post")
    }

    /// The terms of every taxonomy (or of `taxonomy`), or the one with `id`.
    pub(crate) async fn terms_of(&self, taxonomy: &str, id: &str) -> laravel::Result<Vec<Term>> {
        let mut out = Vec::new();
        if !self.has_blog() {
            return Ok(out);
        }
        for (tx, table, _) in TAXONOMIES {
            if (!taxonomy.is_empty() && taxonomy != *tx) || !has_table(table).await {
                continue;
            }
            let mut query = db::table(*table)
                .order_by(col("name").asc())
                .order_by(col("id").asc());
            if !id.is_empty() {
                query = query.filter(col("id").eq(id.to_owned()));
            }
            let rows: Vec<Row> = query.get().await?;
            for r in &rows {
                let (created_at, updated_at) = stamps(&r.0);
                out.push(Term {
                    id: text(&r.0, "id"),
                    locale: self.locale.clone(),
                    taxonomy_id: (*tx).to_owned(),
                    name: text(&r.0, "name"),
                    slug: text(&r.0, "slug"),
                    description: text(&r.0, "description"),
                    version: version_of(&r.0),
                    created_at,
                    updated_at,
                });
            }
        }
        Ok(out)
    }

    pub(crate) async fn taxonomies(&self) -> laravel::Result<Vec<Taxonomy>> {
        let mut out = Vec::new();
        if !self.has_blog() {
            return Ok(out);
        }
        for (tx, table, label) in TAXONOMIES {
            if !has_table(table).await {
                continue;
            }
            out.push(Taxonomy {
                definition: TaxonomyDefinition {
                    id: (*tx).to_owned(),
                    locale: self.locale.clone(),
                    label: (*label).to_owned(),
                    mode: "flat".into(),
                    assigned_to_kinds: vec!["post".into()],
                    public: true,
                    version: 1,
                },
                terms: self.terms_of(tx, "").await?,
            });
        }
        Ok(out)
    }

    /// The comments the reader may see: without `comments:read`, the approved comments of
    /// published posts; with it, every comment (`status` narrows to one contract status).
    pub(crate) async fn comments_of(
        &self,
        all: bool,
        entry_id: &str,
        id: &str,
        status: &str,
    ) -> laravel::Result<Vec<Comment>> {
        if !self.has_blog() || !has_table("comments").await || !has_table("posts").await {
            return Ok(Vec::new());
        }
        let mut query = db::table("comments")
            .order_by(col("created_at").asc())
            .order_by(col("id").asc());
        if all {
            if !status.is_empty() {
                query = query.filter(col("status").eq(starter_comment_status(status).to_owned()));
            }
        } else {
            if !status.is_empty() && status != "approved" {
                return Ok(Vec::new());
            }
            let published: Vec<Row> = db::table("posts")
                .filter(col("status").eq(PUBLISHED))
                .get()
                .await?;
            let ids: Vec<String> = published.iter().map(|r| text(&r.0, "id")).collect();
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            query = query.filter(col("status").eq("approved") & col("post_id").is_in(ids));
        }
        if !entry_id.is_empty() {
            query = query.filter(col("post_id").eq(entry_id.to_owned()));
        }
        if !id.is_empty() {
            query = query.filter(col("id").eq(id.to_owned()));
        }
        let rows: Vec<Row> = query.get().await?;
        Ok(rows
            .iter()
            .map(|r| {
                let (created_at, updated_at) = stamps(&r.0);
                Comment {
                    id: text(&r.0, "id"),
                    entry_id: text(&r.0, "post_id"),
                    content: text(&r.0, "body"),
                    status: comment_status(&text(&r.0, "status")).to_owned(),
                    locale: self.locale.clone(),
                    author_name: text(&r.0, "author_name"),
                    version: version_of(&r.0),
                    created_at,
                    updated_at,
                }
            })
            .collect())
    }

    /// The published pages with `show_in_nav`, by position.
    pub(crate) async fn primary_menu(&self) -> laravel::Result<Menu> {
        let mut menu = Menu {
            id: "primary".into(),
            location: "primary".into(),
            locale: self.locale.clone(),
            items: Vec::new(),
        };
        if !self.site.kinds.contains(&"page") || !has_table("pages").await {
            return Ok(menu);
        }
        let rows: Vec<Row> = db::table("pages")
            .filter(col("status").eq(PUBLISHED) & col("show_in_nav").eq(1))
            .order_by(col("position").asc())
            .order_by(col("id").asc())
            .get()
            .await?;
        for (i, r) in rows.iter().enumerate() {
            let id = text(&r.0, "id");
            let slug = text(&r.0, "slug");
            let label = or(text(&r.0, "title").trim(), &slug).to_owned();
            menu.items.push(MenuItem {
                id: id.clone(),
                label,
                url: format!("/p/{slug}"),
                order: i64::try_from(i).unwrap_or(i64::MAX),
                target: Some(MenuTarget {
                    kind: "page".into(),
                    id,
                }),
            });
        }
        Ok(menu)
    }

    /// The site record: the title, the language and the description setting when there is one.
    pub(crate) async fn settings(&self) -> laravel::Result<Settings> {
        let mut s = Settings {
            id: "site".into(),
            locale: self.locale.clone(),
            title: self.site.name.clone(),
            description: String::new(),
            language: self.locale.clone(),
            version: 1,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let rows: Vec<Row> = if has_table("settings").await {
            db::table("settings")
                .order_by(col("created_at").asc())
                .order_by(col("id").asc())
                .get()
                .await?
        } else {
            Vec::new()
        };
        for r in &rows {
            if s.description.is_empty()
                && matches!(
                    text(&r.0, "name").as_str(),
                    "description" | "site_description" | "tagline"
                )
            {
                s.description = text(&r.0, "value");
            }
            let (c, u) = stamps(&r.0);
            if s.created_at.is_empty() || c < s.created_at {
                s.created_at = c;
            }
            if u > s.updated_at {
                s.updated_at = u;
            }
            s.version = s.version.max(version_of(&r.0));
        }
        if s.created_at.is_empty() && has_table("admin_users").await {
            let first: Option<Row> = db::table("admin_users")
                .order_by(col("created_at").asc())
                .first()
                .await?;
            if let Some(r) = first {
                (s.created_at, s.updated_at) = stamps(&r.0);
            }
        }
        if s.created_at.is_empty() {
            s.created_at = EPOCH.into();
        }
        if s.updated_at.is_empty() {
            s.updated_at = s.created_at.clone();
        }
        Ok(s)
    }

    /// The record types the adapter serves (`manifest.schema.json`).
    pub(crate) async fn manifest(&self) -> laravel::Result<Value> {
        let fields = serde_json::json!([
            {"id": "title", "label": "Title", "type": "text", "required": true},
            {"id": "slug", "label": "Slug", "type": "string", "required": true},
            {"id": "content", "label": "Content", "type": "markdown"},
            {"id": "excerpt", "label": "Excerpt", "type": "textarea"},
        ]);
        let record = |id: &str, label: &str, fields: Value| {
            serde_json::json!({"id": id, "label": label, "schema_version": crate::CODEX_VERSION,
                "owner_module": "fastyrusty-starter", "scope": "global", "fields": fields,
                "capabilities": ["read", "write"], "visibility": PUBLIC})
        };
        let mut resources = Vec::new();
        for src in self.sources() {
            if !has_table(src.table).await {
                continue;
            }
            let mut all = fields.clone();
            if let Some(list) = all.as_array_mut() {
                list.extend(kind_metadata(src.kind));
            }
            let mut res = serde_json::json!({"record": record(src.kind, kind_label(src.kind).unwrap_or(src.kind), all)});
            if src.kind == "post" {
                res["taxonomies"] = serde_json::json!(["category", "tag"]);
            }
            resources.push(res);
        }
        if has_table("content_types").await {
            let types: Vec<Row> = db::table("content_types")
                .order_by(col("slug").asc())
                .get()
                .await?;
            for t in &types {
                let slug = text(&t.0, "slug");
                if !kind_ok(&slug) || kind_label(&slug).is_some() {
                    continue;
                }
                let declared: Vec<Value> =
                    serde_json::from_str::<Vec<Value>>(&text(&t.0, "fields_json"))
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|f| {
                            let name = f.get("name").and_then(Value::as_str)?;
                            let label = f.get("label").and_then(Value::as_str).unwrap_or(name);
                            let kind = f.get("type").and_then(Value::as_str).unwrap_or("text");
                            let mut field = codex_field(&format!("field:{name}"), label, kind);
                            if f.get("required").and_then(Value::as_bool) == Some(true) {
                                field["required"] = Value::Bool(true);
                            }
                            let options: Vec<Value> = f
                                .get("options")
                                .and_then(Value::as_array)
                                .map(|list| {
                                    list.iter()
                                        .filter_map(|o| {
                                            let value = o.get("value").and_then(Value::as_str)?;
                                            let label = o
                                                .get("label")
                                                .and_then(Value::as_str)
                                                .unwrap_or(value);
                                            Some(
                                                serde_json::json!({"value": value, "label": label}),
                                            )
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            if !options.is_empty() {
                                field["options"] = Value::from(options);
                            }
                            Some(field)
                        })
                        .collect();
                let mut fs = vec![
                    serde_json::json!({"id": "title", "label": "Title", "type": "text", "required": true}),
                    serde_json::json!({"id": "slug", "label": "Slug", "type": "string"}),
                ];
                fs.extend(declared);
                let name = text(&t.0, "name");
                resources.push(
                    serde_json::json!({"record": record(&slug, or(&name, &slug), Value::from(fs))}),
                );
            }
        }
        // Codex manifest.schema.json allows no other keys (Manifest and Resource are closed): the
        // content types API is found through openapi.json, and a runtime record type's id is
        // the slug /content-types/{id} takes.
        Ok(
            serde_json::json!({"name": self.site.name, "version": self.site.version, "resources": resources}),
        )
    }
}

/// The starter's taxonomies: categories and tags of the blog (flat).
pub(crate) const TAXONOMIES: &[(&str, &str, &str)] = &[
    ("category", "categories", "Categories"),
    ("tag", "tags", "Tags"),
];

/// Sorts a table's rows the way the site lists them.
fn sort_rows(kind: &str, rows: &mut [Row]) {
    match kind {
        "post" => rows.sort_by(|a, b| {
            let at =
                |r: &Row| or(&text(&r.0, "published_at"), &text(&r.0, "created_at")).to_owned();
            at(b)
                .cmp(&at(a))
                .then(text(&b.0, "id").cmp(&text(&a.0, "id")))
        }),
        "case" => rows.sort_by(|a, b| {
            text(&b.0, "created_at")
                .cmp(&text(&a.0, "created_at"))
                .then(text(&a.0, "id").cmp(&text(&b.0, "id")))
        }),
        _ => rows.sort_by(|a, b| {
            int(&a.0, "position")
                .unwrap_or(0)
                .cmp(&int(&b.0, "position").unwrap_or(0))
                .then(text(&a.0, "id").cmp(&text(&b.0, "id")))
        }),
    }
}

/// A manifest field of a Codex field type for a panel field type (`CONTENT_FIELD_MANIFEST_V1` of
/// ui8kit/contract, `x-manifest-projection` of content-type.schema.json): the panel type survives
/// as a Codex rule (`fastygo.codex/*`) or a `ui_hint`. The value types of the built-in kinds'
/// metadata take the same way: `integer` (rule `fastygo.codex/integer`), `media` (hint `image`),
/// `href` (hint `href`: a path on this site or an http(s) URL) and `id` (a `relation`). An unknown
/// type is `text`. The Go twin is `codexField` in `internal/managed/discovery.go`.
pub(crate) fn codex_field(id: &str, label: &str, panel_type: &str) -> Value {
    let (ty, rule, hint) = match panel_type {
        "string" => ("string", "", ""),
        "email" => ("string", "", "email"),
        "url" => ("string", "fastygo.codex/uri", ""),
        "textarea" => ("textarea", "", ""),
        "markdown" => ("markdown", "", ""),
        "number" => ("number", "", ""),
        "integer" => ("number", "fastygo.codex/integer", ""),
        "money" => ("number", "fastygo.codex/money", ""),
        "select" => ("select", "", ""),
        "relation" | "id" => ("relation", "", ""),
        "relation_many" => ("relation", "", "many"),
        "boolean" => ("boolean", "", ""),
        "date" => ("string", "", "date"),
        "datetime" => ("datetime", "", ""),
        "image" | "media" => ("string", "", "image"),
        "file" => ("string", "", "file"),
        "href" => ("string", "", "href"),
        "slug" => ("string", "", "slug"),
        "json" => ("json", "", ""),
        "color" => ("string", "", "color"),
        _ => ("text", "", ""),
    };
    let mut field = serde_json::json!({"id": id, "label": label, "type": ty});
    if !rule.is_empty() {
        field["rules"] = serde_json::json!([{"name": rule}]);
    }
    if !hint.is_empty() {
        field["ui_hint"] = Value::from(hint);
    }
    field
}

/// The metadata keys each built-in kind stores, as manifest fields with namespace `metadata`;
/// their value types (string, boolean, integer, date, media, href, id) become Codex field types
/// through [`codex_field`]. The Go twin is `kindMetadata` in `internal/managed/discovery.go`.
fn kind_metadata(kind: &str) -> Vec<Value> {
    let f = |id: &str, label: &str, ty: &str| {
        let mut field = codex_field(id, label, ty);
        field["namespace"] = Value::from("metadata");
        field
    };
    match kind {
        "post" => vec![
            f("author", "Author", "string"),
            f("cover_image", "Cover image", "media"),
        ],
        "page" => vec![f("show_in_nav", "Show in navigation", "boolean")],
        "service" => vec![
            f("icon", "Icon", "string"),
            f("price_from_cents", "Price from (cents)", "integer"),
            f("stage", "Stage", "string"),
            f("action_label", "Action label", "string"),
            f("action_href", "Action link", "href"),
            f("secondary_action_label", "Secondary action label", "string"),
            f("secondary_action_href", "Secondary action link", "href"),
        ],
        "case" => vec![
            f("client", "Client", "string"),
            f("cover_image", "Cover image", "media"),
            f("service_id", "Service", "id"),
            f("completed_on", "Completed on", "date"),
        ],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_become_rfc3339_utc() {
        assert_eq!(stamp("2026-12-04T01:45:00Z"), "2026-12-04T01:45:00Z");
        assert_eq!(stamp("2026-12-04 01:45:00"), "2026-12-04T01:45:00Z");
        assert_eq!(stamp("2026-12-04"), "2026-12-04T00:00:00Z");
        assert_eq!(stamp(""), "");
        assert_eq!(stamp("soon"), "");
    }

    #[test]
    fn pages_are_clamped() {
        let all: Vec<i32> = (0..120).collect();
        let p = page_of(1, 0, &all);
        assert_eq!((p.data.len(), p.per_page, p.total), (50, 50, 120));
        let p = page_of(2, 500, &all);
        assert_eq!((p.data.len(), p.per_page, p.page), (20, 100, 2));
        let p = page_of(9, 50, &all);
        assert!(p.data.is_empty());
    }

    #[test]
    fn panel_types_become_codex_field_types() {
        let f = codex_field("field:site", "Site", "url");
        assert_eq!(f["type"], "string");
        assert_eq!(f["rules"][0]["name"], "fastygo.codex/uri");
        let f = codex_field("field:price", "Price", "money");
        assert_eq!(
            (f["type"].as_str(), f["rules"][0]["name"].as_str()),
            (Some("number"), Some("fastygo.codex/money"))
        );
        assert_eq!(codex_field("x", "X", "relation_many")["ui_hint"], "many");
        assert_eq!(codex_field("x", "X", "media")["ui_hint"], "image");
        assert_eq!(codex_field("x", "X", "id")["type"], "relation");
        assert_eq!(codex_field("x", "X", "weird")["type"], "text");
        assert!(codex_field("x", "X", "text").get("ui_hint").is_none());
    }

    #[test]
    fn statuses_map_to_the_contract() {
        assert_eq!(comment_status("pending"), "hold");
        assert_eq!(comment_status("approved"), "approved");
        assert_eq!(comment_status("weird"), "hold");
        assert_eq!(starter_comment_status("hold"), "pending");
        let mut rec = Record::new();
        rec.insert("status".into(), Value::from("new"));
        assert_eq!(entry_status(&rec), "draft");
        assert!(kind_ok("recipes") && !kind_ok("Recipes") && !kind_ok("") && !kind_ok("9x"));
    }
}
