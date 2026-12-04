//! A resource: one kind of record in the panel, with its form, table, storage and input type.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::http::Request;
use laravel::validation::ValidatesRequest;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::schema::{Form, Table};
use crate::store::Source;
use crate::values::Record;

/// A boxed `Send` future, for stored async callbacks.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Validates a request with a typed `#[laravel::input]` struct and returns its fields as JSON.
pub type TypedInput =
    Arc<dyn for<'a> Fn(&'a Request) -> BoxFuture<'a, laravel::Result<Record>> + Send + Sync>;

/// One admin resource: a table (or content type) with its form, list table and rules.
#[derive(Clone)]
pub struct Resource {
    /// URL segment: `/admin/r/{slug}`.
    pub slug: String,
    /// Singular label.
    pub label: String,
    /// Plural label (sidebar, list title).
    pub plural: String,
    /// Icon name from `ui::icons`.
    pub icon: String,
    /// Sidebar group.
    pub group: Option<String>,
    /// Order within the group.
    pub sort: i32,
    /// Where records are stored.
    pub source: Source,
    /// Create/edit form.
    pub form: Form,
    /// List page: columns, filters, actions.
    pub table: Table,
    /// Column shown as the record's title (breadcrumbs, relation labels).
    pub title_column: String,
    /// Typed validation set with [`Resource::input`].
    pub input: Option<TypedInput>,
    /// List only: no create, update or delete for anyone.
    pub read_only: bool,
    /// Whether `created_at`/`updated_at` are written.
    pub timestamps: bool,
    /// Public URL pattern, `{slug}`/`{id}` replaced: `/blog/{slug}`.
    pub public_url: Option<String>,
    /// Set for resources generated from a runtime content type.
    pub content_type: Option<String>,
}

impl std::fmt::Debug for Resource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resource")
            .field("slug", &self.slug)
            .finish_non_exhaustive()
    }
}

impl Resource {
    /// A resource stored in `table`; its slug is the table name.
    pub fn table(table: &str) -> Self {
        assert!(
            crate::util::is_identifier(table),
            "`{table}` is not a plain SQL identifier"
        );
        let label = crate::schema::humanize(table);
        Self {
            slug: table.replace('_', "-"),
            plural: label.clone(),
            label: label.trim_end_matches('s').to_owned(),
            icon: "layers".into(),
            group: None,
            sort: 0,
            source: Source::Table(table.to_owned()),
            form: Form::new(),
            table: Table::new(),
            title_column: "name".into(),
            input: None,
            read_only: false,
            timestamps: true,
            public_url: None,
            content_type: None,
        }
    }

    /// Singular and plural labels.
    pub fn label(mut self, singular: &str, plural: &str) -> Self {
        self.label = singular.into();
        self.plural = plural.into();
        self
    }
    /// URL segment (default: the table name).
    pub fn slug(mut self, slug: &str) -> Self {
        self.slug = slug.into();
        self
    }
    /// Sidebar icon.
    pub fn icon(mut self, icon: &str) -> Self {
        self.icon = icon.into();
        self
    }
    /// Sidebar group.
    pub fn group(mut self, group: &str) -> Self {
        self.group = Some(group.into());
        self
    }
    /// Order within the sidebar group.
    pub fn sort(mut self, sort: i32) -> Self {
        self.sort = sort;
        self
    }
    /// The create/edit form.
    pub fn form(mut self, form: Form) -> Self {
        self.form = form;
        self
    }
    /// The list table.
    pub fn columns(mut self, table: Table) -> Self {
        self.table = table;
        self
    }
    /// Column used as the record title.
    pub fn title(mut self, column: &str) -> Self {
        self.title_column = column.into();
        self
    }
    /// Make the resource list-only.
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
    /// Do not write `created_at`/`updated_at`.
    pub fn without_timestamps(mut self) -> Self {
        self.timestamps = false;
        self
    }
    /// Public URL pattern for "View" links, e.g. `/posts/{slug}`.
    pub fn public_url(mut self, pattern: &str) -> Self {
        self.public_url = Some(pattern.into());
        self
    }

    /// Validate creates and updates with a typed `#[laravel::input]` struct before the form schema
    /// normalizes values. The struct's rules and `#[validate(authorize(..))]` run first; only
    /// fields that are both in the struct and in the form are written.
    pub fn input<T>(mut self) -> Self
    where
        T: DeserializeOwned + ValidatesRequest + Serialize + Send + 'static,
    {
        self.input = Some(Arc::new(|request: &Request| {
            Box::pin(async move {
                let input: T = request.validate().await?;
                let value = serde_json::to_value(&input)
                    .map_err(|e| laravel::abort_with(500, e.to_string()))?;
                Ok(value.as_object().cloned().unwrap_or_default())
            })
        }));
        self
    }

    /// The public URL of a record from `public_url`, if it has the needed values.
    pub fn public_link(&self, record: &Record) -> Option<String> {
        let pattern = self.public_url.as_ref()?;
        let mut url = pattern.clone();
        for key in ["slug", "id"] {
            let needle = format!("{{{key}}}");
            if url.contains(&needle) {
                let value = record.get(key).and_then(|v| v.as_str())?;
                url = url.replace(&needle, value);
            }
        }
        Some(url)
    }
}
