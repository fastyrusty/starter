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

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Validates a request with a typed `#[laravel::input]` struct and returns its fields as JSON.
pub type TypedInput =
    Arc<dyn for<'a> Fn(&'a Request) -> BoxFuture<'a, laravel::Result<Record>> + Send + Sync>;

#[derive(Clone)]
pub struct Resource {
    /// URL segment: `/admin/r/{slug}`.
    pub slug: String,
    pub label: String,
    pub plural: String,
    pub icon: String,
    pub group: Option<String>,
    pub sort: i32,
    pub source: Source,
    pub form: Form,
    pub table: Table,
    /// Column shown as the record's title (breadcrumbs, relation labels).
    pub title_column: String,
    pub input: Option<TypedInput>,
    pub read_only: bool,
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

    pub fn label(mut self, singular: &str, plural: &str) -> Self {
        self.label = singular.into();
        self.plural = plural.into();
        self
    }
    pub fn slug(mut self, slug: &str) -> Self {
        self.slug = slug.into();
        self
    }
    pub fn icon(mut self, icon: &str) -> Self {
        self.icon = icon.into();
        self
    }
    pub fn group(mut self, group: &str) -> Self {
        self.group = Some(group.into());
        self
    }
    pub fn sort(mut self, sort: i32) -> Self {
        self.sort = sort;
        self
    }
    pub fn form(mut self, form: Form) -> Self {
        self.form = form;
        self
    }
    pub fn columns(mut self, table: Table) -> Self {
        self.table = table;
        self
    }
    pub fn title(mut self, column: &str) -> Self {
        self.title_column = column.into();
        self
    }
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
    pub fn without_timestamps(mut self) -> Self {
        self.timestamps = false;
        self
    }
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
