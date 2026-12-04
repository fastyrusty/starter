//! Runtime content types: admins define a collection (name, slug, field schema) and its records
//! are stored generically in `content_records` with a JSON document, validated by the schema.

use laravel::db::{self, col};
use serde_json::Value;

use crate::resource::Resource;
use crate::schema::{
    Action, Choice, Column, Field, FieldType, Filter, Form, Relation, Table, choices,
};
use crate::store::{Row, Source};

/// A content type created at runtime in `/admin/types`; its records live in `content_records`.
#[derive(Clone, Debug, serde::Serialize)]
pub struct ContentType {
    /// ULID.
    pub id: String,
    /// URL segment: `/c/{slug}` and `/admin/r/type-{slug}`.
    pub slug: String,
    /// Display name.
    pub name: String,
    /// Shown under the name in the panel.
    pub description: String,
    /// Icon name from `ui::icons`.
    pub icon: String,
    /// The fields, validated like a code-defined form.
    pub fields: Vec<Field>,
}

impl ContentType {
    fn from_row(row: &Row) -> Option<Self> {
        let get = |k: &str| row.0.get(k).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            id: get("id")?,
            slug: get("slug")?,
            name: get("name").unwrap_or_default(),
            description: get("description").unwrap_or_default(),
            icon: get("icon").unwrap_or_else(|| "database".into()),
            fields: get("fields_json")
                .and_then(|j| serde_json::from_str(&j).ok())
                .unwrap_or_default(),
        })
    }

    /// Every content type, by name.
    pub async fn all() -> laravel::Result<Vec<Self>> {
        let rows: Vec<Row> = db::table("content_types")
            .order_by(col("name").asc())
            .get()
            .await?;
        Ok(rows.iter().filter_map(Self::from_row).collect())
    }

    /// The content type with this id.
    pub async fn find(id: &str) -> laravel::Result<Option<Self>> {
        let row: Option<Row> = db::table("content_types")
            .filter(col("id").eq(id.to_owned()))
            .first()
            .await?;
        Ok(row.as_ref().and_then(Self::from_row))
    }

    /// The content type with this slug.
    pub async fn find_by_slug(slug: &str) -> laravel::Result<Option<Self>> {
        let row: Option<Row> = db::table("content_types")
            .filter(col("slug").eq(slug.to_owned()))
            .first()
            .await?;
        Ok(row.as_ref().and_then(Self::from_row))
    }

    /// The panel resource for this type's records (`/admin/r/{slug}`).
    pub fn resource(&self) -> Resource {
        let mut fields = self.fields.clone();
        if !fields.iter().any(|f| f.name == "status") {
            fields.push(
                Field::select(
                    "status",
                    choices(&[("draft", "Draft"), ("published", "Published")]),
                )
                .default_value("draft")
                .required(),
            );
        }
        let title = fields
            .iter()
            .find(|f| matches!(f.kind, FieldType::Text) && (f.name == "title" || f.name == "name"))
            .or_else(|| fields.iter().find(|f| f.kind == FieldType::Text))
            .map(|f| f.name.clone())
            .unwrap_or_else(|| "id".into());

        let mut table = Table::new().sort("created_at", true);
        for field in fields.iter().filter(|f| f.name != "status").take(3) {
            let column = match field.kind {
                FieldType::Boolean => Column::boolean(&field.name),
                FieldType::Money => Column::money(&field.name),
                FieldType::Image => Column::image(&field.name),
                FieldType::Date | FieldType::Datetime => Column::date(&field.name),
                FieldType::Number => Column::number(&field.name),
                FieldType::Select => Column::badge(&field.name),
                FieldType::Relation => {
                    let mut c = Column::new(&field.name, crate::schema::ColumnType::Relation);
                    c.relation = field.relation.clone();
                    c
                }
                _ => Column::text(&field.name),
            };
            let searchable = matches!(
                field.kind,
                FieldType::Text
                    | FieldType::Email
                    | FieldType::Slug
                    | FieldType::Textarea
                    | FieldType::Markdown
            );
            let mut column = column.label(&field.label).sortable();
            if searchable {
                column = column.searchable();
            }
            table = table.column(column);
        }
        table = table
            .column(
                Column::badge("status")
                    .tones(&[("published", "success"), ("draft", "warning")])
                    .sortable(),
            )
            .column(Column::date("updated_at").label("Updated").sortable())
            .filter(Filter::select(
                "status",
                choices(&[("draft", "Draft"), ("published", "Published")]),
            ))
            .bulk(Action::set("publish", "Publish", "status", "published"))
            .bulk(Action::set("unpublish", "Move to draft", "status", "draft"));

        let mut resource = Resource::table("content_records")
            .slug(&self.slug)
            .label(&self.name, &self.name)
            .icon(&self.icon)
            .group("Content types")
            .form(Form::new().fields(fields))
            .columns(table)
            .title(&title)
            .public_url(&format!("/c/{}/{{id}}", self.slug));
        resource.source = Source::Records {
            type_id: self.id.clone(),
        };
        resource.content_type = Some(self.id.clone());
        resource
    }
}

/// Parse an options text `draft:Draft, published:Published` (or `a, b, c`).
pub fn parse_options(text: &str) -> Vec<Choice> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|item| match item.split_once(':') {
            Some((value, label)) => Choice::new(value.trim(), label.trim()),
            None => Choice::new(item, item),
        })
        .collect()
}

/// Choices as the types form edits them: `value:Label, value:Label`.
pub fn options_text(options: &[Choice]) -> String {
    options
        .iter()
        .map(|c| format!("{}:{}", c.value, c.label))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Parse a relation target `companies.name` (table) or `type:authors.name` (content type).
pub fn parse_relation(text: &str) -> Option<Relation> {
    let (content_type, rest) = match text.trim().strip_prefix("type:") {
        Some(rest) => (true, rest),
        None => (false, text.trim()),
    };
    let (target, label) = rest
        .split_once('.')
        .unwrap_or((rest, if content_type { "title" } else { "name" }));
    let valid = if content_type {
        crate::util::is_slug(target)
    } else {
        crate::util::is_identifier(target)
    };
    (valid && !label.is_empty()).then(|| Relation {
        target: target.into(),
        label: label.into(),
        content_type,
    })
}

/// A relation as the types form edits it: `table.column` or `type:slug.field`.
pub fn relation_text(relation: &Option<Relation>) -> String {
    match relation {
        Some(r) if r.content_type => format!("type:{}.{}", r.target, r.label),
        Some(r) => format!("{}.{}", r.target, r.label),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_options_and_relations() {
        let opts = parse_options("draft:Draft, published:Published");
        assert_eq!(opts.len(), 2);
        assert_eq!(opts[1].label, "Published");
        let rel = parse_relation("type:authors.name").unwrap();
        assert!(rel.content_type);
        assert_eq!(rel.target, "authors");
        assert!(parse_relation("bad table.x").is_none());
    }
}
