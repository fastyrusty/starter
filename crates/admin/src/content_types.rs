//! Runtime content types: admins define a collection (name, slug, field schema) and its records
//! are stored generically in `content_records` with a JSON document, validated by the schema.

use laravel::db::{self, col};
use laravel::validation::InvalidInput;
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

    /// The fields a record of this type stores: the declared ones plus `status` (draft or
    /// published) when the type has none.
    pub fn record_fields(&self) -> Vec<Field> {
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
        fields
    }

    /// The panel resource for this type's records (`/admin/r/{slug}`).
    pub fn resource(&self) -> Resource {
        let fields = self.record_fields();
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

/// One field row of the content type form.
#[laravel::input]
pub struct FieldRow {
    /// Field name.
    #[validate(max_length(63))]
    pub name: Option<String>,
    /// Label.
    #[validate(max_length(120))]
    pub label: Option<String>,
    /// Field type (snake_case).
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Required checkbox.
    #[serde(default)]
    pub required: bool,
    /// Select options: `value:Label, ...`.
    pub options: Option<String>,
    /// Relation: `table.column` or `type:slug.field`.
    pub relation: Option<String>,
    /// Help text.
    pub help: Option<String>,
}

/// The fields of a content type from its form rows (empty names are skipped). The panel's
/// `/admin/types` form and the managed API (`/api/v1/content-types`) share it.
pub fn build_fields(rows: &[FieldRow]) -> Result<Vec<Field>, InvalidInput> {
    let mut errors = InvalidInput::new();
    let mut fields: Vec<Field> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let Some(name) = row.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) else {
            continue;
        };
        if !crate::util::is_identifier(name)
            || ["id", "type_id", "created_at", "updated_at"].contains(&name)
        {
            errors.add(
                format!("fields.{index}.name"),
                "Use lowercase letters, digits and underscores (not id/created_at/updated_at).",
            );
            continue;
        }
        if fields.iter().any(|f| f.name == name) {
            errors.add(
                format!("fields.{index}.name"),
                "Each field needs a unique name.",
            );
            continue;
        }
        let Some(kind) = row.kind.as_deref().and_then(FieldType::parse) else {
            errors.add(format!("fields.{index}.type"), "Choose a field type.");
            continue;
        };
        let mut field = Field::new(name, kind);
        if let Some(label) = row.label.as_deref().filter(|l| !l.trim().is_empty()) {
            field.label = label.trim().to_owned();
        }
        field.required = row.required;
        field.help = row.help.clone().filter(|h| !h.trim().is_empty());
        if kind == FieldType::Select {
            field.options = parse_options(row.options.as_deref().unwrap_or(""));
            if field.options.is_empty() {
                errors.add(
                    format!("fields.{index}.options"),
                    "A select needs options, like draft:Draft, published:Published.",
                );
            }
        }
        if matches!(kind, FieldType::Relation | FieldType::RelationMany) {
            field.relation = row.relation.as_deref().and_then(parse_relation);
            if field.relation.is_none() {
                errors.add(
                    format!("fields.{index}.relation"),
                    "A relation needs a target like companies.name or type:authors.title.",
                );
            }
        }
        if kind == FieldType::Slug {
            field.source = fields
                .iter()
                .find(|f| f.kind == FieldType::Text)
                .map(|f| f.name.clone());
            field.unique = true;
        }
        fields.push(field);
    }
    if fields.is_empty() {
        errors.add("fields", "Add at least one field.");
    }
    if errors.is_empty() {
        Ok(fields)
    } else {
        Err(errors)
    }
}

/// Slugs a content type cannot take: the panel's own pages under `/admin`.
pub const RESERVED_SLUGS: &[&str] = &["types", "media", "login", "logout"];

/// What a content type save writes.
#[derive(Clone, Debug)]
pub struct TypeValues {
    /// Display name.
    pub name: String,
    /// URL slug.
    pub slug: String,
    /// Description.
    pub description: String,
    /// Icon name.
    pub icon: String,
    /// The fields (from [`build_fields`]).
    pub fields: Vec<Field>,
}

/// Whether another content type (not `except`) has this slug.
pub async fn slug_taken(slug: &str, except: Option<&str>) -> laravel::Result<bool> {
    let mut taken = db::table("content_types").filter(col("slug").eq(slug.to_owned()));
    if let Some(id) = except {
        taken = taken.filter(col("id").ne(id.to_owned()));
    }
    taken.exists().await
}

/// Inserts (`id` = `None`) or updates a content type; returns its id. Validation is the caller's.
pub async fn save(id: Option<&str>, v: &TypeValues) -> laravel::Result<String> {
    let fields_json = serde_json::to_string(&v.fields).unwrap_or_else(|_| "[]".into());
    let now = crate::util::now();
    let values = db::Values::new()
        .set("name", v.name.clone())
        .set("slug", v.slug.clone())
        .set("description", v.description.clone())
        .set("icon", v.icon.clone())
        .set("fields_json", fields_json)
        .set("updated_at", now.clone());
    match id {
        Some(id) => {
            db::table("content_types")
                .filter(col("id").eq(id.to_owned()))
                .update(values)
                .await?;
            Ok(id.to_owned())
        }
        None => {
            let id = crate::util::new_id();
            db::table("content_types")
                .insert(values.set("id", id.clone()).set("created_at", now))
                .await?;
            Ok(id)
        }
    }
}

/// Deletes a content type and its records.
pub async fn delete(id: &str) -> laravel::Result<()> {
    db::table("content_records")
        .filter(col("type_id").eq(id.to_owned()))
        .delete()
        .await?;
    db::table("content_types")
        .filter(col("id").eq(id.to_owned()))
        .delete()
        .await?;
    Ok(())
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
