//! Declarative building blocks: fields (forms), columns and filters (tables), actions.
//!
//! The same [`Field`] type describes a static resource's form and a runtime content type's
//! schema, so both share rendering and validation. Fields serialize to JSON (`content_types.fields_json`).

use serde::{Deserialize, Serialize};

/// Every field type the panel knows. Adding one: see `.cursor/skills/add-field-type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    #[default]
    Text,
    Email,
    Url,
    Textarea,
    /// Markdown source, rendered with the `markdown` filter on public pages.
    Markdown,
    Number,
    /// Integer minor units (cents) in the database; the form shows `12.34`.
    Money,
    Select,
    /// One id of another table/content type.
    Relation,
    /// A JSON array of ids of another table/content type.
    RelationMany,
    Boolean,
    /// `YYYY-MM-DD`.
    Date,
    /// ISO-8601 UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    Datetime,
    /// A path from the media library (`/media/...`) or an absolute URL.
    Image,
    File,
    /// `[a-z0-9-]+`, filled from `source` when left empty.
    Slug,
    /// Any JSON document, stored as text.
    Json,
    Color,
}

impl FieldType {
    pub const ALL: [FieldType; 18] = [
        FieldType::Text,
        FieldType::Email,
        FieldType::Url,
        FieldType::Textarea,
        FieldType::Markdown,
        FieldType::Number,
        FieldType::Money,
        FieldType::Select,
        FieldType::Relation,
        FieldType::RelationMany,
        FieldType::Boolean,
        FieldType::Date,
        FieldType::Datetime,
        FieldType::Image,
        FieldType::File,
        FieldType::Slug,
        FieldType::Json,
        FieldType::Color,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FieldType::Text => "text",
            FieldType::Email => "email",
            FieldType::Url => "url",
            FieldType::Textarea => "textarea",
            FieldType::Markdown => "markdown",
            FieldType::Number => "number",
            FieldType::Money => "money",
            FieldType::Select => "select",
            FieldType::Relation => "relation",
            FieldType::RelationMany => "relation_many",
            FieldType::Boolean => "boolean",
            FieldType::Date => "date",
            FieldType::Datetime => "datetime",
            FieldType::Image => "image",
            FieldType::File => "file",
            FieldType::Slug => "slug",
            FieldType::Json => "json",
            FieldType::Color => "color",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// Build choices from `[("value", "Label"), ...]`.
pub fn choices(items: &[(&str, &str)]) -> Vec<Choice> {
    items
        .iter()
        .map(|(value, label)| Choice::new(*value, *label))
        .collect()
}

/// Where a relation field reads its options from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    /// A table name, or a content type slug when `content_type` is true.
    pub target: String,
    /// The column (or content field) shown as the option label.
    pub label: String,
    #[serde(default)]
    pub content_type: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Field {
    pub name: String,
    pub label: String,
    #[serde(rename = "type", default)]
    pub kind: FieldType,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Choice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<Relation>,
    /// For slugs: the field to derive the slug from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
    #[serde(default)]
    pub unique: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    /// Take the full form width.
    #[serde(default)]
    pub wide: bool,
}

macro_rules! field_ctor {
    ($($fn:ident => $kind:ident),* $(,)?) => {
        $(
            pub fn $fn(name: &str) -> Self {
                Self::new(name, FieldType::$kind)
            }
        )*
    };
}

impl Field {
    pub fn new(name: &str, kind: FieldType) -> Self {
        let wide = matches!(
            kind,
            FieldType::Textarea | FieldType::Markdown | FieldType::Json | FieldType::RelationMany
        );
        Self {
            name: name.to_owned(),
            label: humanize(name),
            kind,
            wide,
            ..Self::default()
        }
    }

    field_ctor! {
        text => Text, email => Email, url => Url, textarea => Textarea, markdown => Markdown,
        number => Number, money => Money, boolean => Boolean, date => Date, datetime => Datetime,
        image => Image, file => File, json => Json, color => Color,
    }

    pub fn select(name: &str, options: Vec<Choice>) -> Self {
        Self {
            options,
            ..Self::new(name, FieldType::Select)
        }
    }

    pub fn slug(name: &str, source: &str) -> Self {
        Self {
            source: Some(source.to_owned()),
            unique: true,
            ..Self::new(name, FieldType::Slug)
        }
    }

    /// A relation to another table: `Field::relation("company_id", "companies", "name")`.
    pub fn relation(name: &str, table: &str, label: &str) -> Self {
        Self {
            relation: Some(Relation {
                target: table.to_owned(),
                label: label.to_owned(),
                content_type: false,
            }),
            ..Self::new(name, FieldType::Relation)
        }
    }

    pub fn relation_many(name: &str, table: &str, label: &str) -> Self {
        Self {
            relation: Some(Relation {
                target: table.to_owned(),
                label: label.to_owned(),
                content_type: false,
            }),
            ..Self::new(name, FieldType::RelationMany)
        }
    }

    pub fn label(mut self, label: &str) -> Self {
        self.label = label.to_owned();
        self
    }
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    pub fn help(mut self, help: &str) -> Self {
        self.help = Some(help.to_owned());
        self
    }
    pub fn placeholder(mut self, text: &str) -> Self {
        self.placeholder = Some(text.to_owned());
        self
    }
    pub fn max_length(mut self, max: usize) -> Self {
        self.max_length = Some(max);
        self
    }
    pub fn min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }
    pub fn max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }
    pub fn unique(mut self) -> Self {
        self.unique = true;
        self
    }
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
    pub fn default_value(mut self, value: impl Into<serde_json::Value>) -> Self {
        self.default = Some(value.into());
        self
    }
}

/// `company_id` → `Company`, `first_name` → `First name`.
pub fn humanize(name: &str) -> String {
    let base = name
        .strip_suffix("_id")
        .or_else(|| name.strip_suffix("_ids"))
        .unwrap_or(name);
    let text = base.replace('_', " ");
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct Form {
    pub fields: Vec<Field>,
}

impl Form {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn field(mut self, field: Field) -> Self {
        self.fields.push(field);
        self
    }
    pub fn fields(mut self, fields: impl IntoIterator<Item = Field>) -> Self {
        self.fields.extend(fields);
        self
    }
    pub fn get(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnType {
    Text,
    Badge,
    Boolean,
    Money,
    Date,
    Image,
    Relation,
    Number,
}

#[derive(Clone, Debug, Serialize)]
pub struct Column {
    pub name: String,
    pub label: String,
    pub kind: ColumnType,
    pub sortable: bool,
    pub searchable: bool,
    /// Badge tones by value: `[("won", "success")]`.
    pub tones: Vec<(String, String)>,
    /// For relation columns: table and label column.
    pub relation: Option<Relation>,
    pub currency_column: Option<String>,
}

impl Column {
    pub fn new(name: &str, kind: ColumnType) -> Self {
        Self {
            name: name.to_owned(),
            label: humanize(name),
            kind,
            sortable: false,
            searchable: false,
            tones: Vec::new(),
            relation: None,
            currency_column: None,
        }
    }
    pub fn text(name: &str) -> Self {
        Self::new(name, ColumnType::Text)
    }
    pub fn badge(name: &str) -> Self {
        Self::new(name, ColumnType::Badge)
    }
    pub fn boolean(name: &str) -> Self {
        Self::new(name, ColumnType::Boolean)
    }
    pub fn money(name: &str) -> Self {
        Self::new(name, ColumnType::Money)
    }
    pub fn number(name: &str) -> Self {
        Self::new(name, ColumnType::Number)
    }
    pub fn date(name: &str) -> Self {
        Self::new(name, ColumnType::Date)
    }
    pub fn image(name: &str) -> Self {
        Self::new(name, ColumnType::Image)
    }
    pub fn relation(name: &str, table: &str, label: &str) -> Self {
        Self {
            relation: Some(Relation {
                target: table.to_owned(),
                label: label.to_owned(),
                content_type: false,
            }),
            ..Self::new(name, ColumnType::Relation)
        }
    }
    pub fn label(mut self, label: &str) -> Self {
        self.label = label.to_owned();
        self
    }
    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }
    pub fn tones(mut self, tones: &[(&str, &str)]) -> Self {
        self.tones = tones
            .iter()
            .map(|(v, t)| ((*v).to_owned(), (*t).to_owned()))
            .collect();
        self
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Filter {
    pub name: String,
    pub label: String,
    pub options: Vec<Choice>,
}

impl Filter {
    pub fn select(name: &str, options: Vec<Choice>) -> Self {
        Self {
            name: name.to_owned(),
            label: humanize(name),
            options,
        }
    }
    pub fn boolean(name: &str) -> Self {
        Self::select(name, choices(&[("1", "Yes"), ("0", "No")]))
    }
}

/// What a bulk or row action does.
#[derive(Clone, Debug)]
pub enum ActionKind {
    Delete,
    /// Set `column` to `value` on every selected record.
    Set {
        column: String,
        value: serde_json::Value,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct Action {
    pub name: String,
    pub label: String,
    pub destructive: bool,
    #[serde(skip)]
    pub kind: ActionKind,
}

impl Action {
    pub fn delete() -> Self {
        Self {
            name: "delete".into(),
            label: "Delete selected".into(),
            destructive: true,
            kind: ActionKind::Delete,
        }
    }
    /// `Action::set("publish", "Publish", "status", "published")`.
    pub fn set(name: &str, label: &str, column: &str, value: impl Into<serde_json::Value>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            destructive: false,
            kind: ActionKind::Set {
                column: column.into(),
                value: value.into(),
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Table {
    pub columns: Vec<Column>,
    pub filters: Vec<Filter>,
    pub bulk_actions: Vec<Action>,
    pub row_actions: Vec<Action>,
    pub default_sort: (String, bool),
    pub per_page: u64,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            columns: Vec::new(),
            filters: Vec::new(),
            bulk_actions: vec![Action::delete()],
            row_actions: Vec::new(),
            default_sort: ("created_at".into(), true),
            per_page: 20,
        }
    }
}

impl Table {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn column(mut self, column: Column) -> Self {
        self.columns.push(column);
        self
    }
    pub fn filter(mut self, filter: Filter) -> Self {
        self.filters.push(filter);
        self
    }
    pub fn bulk(mut self, action: Action) -> Self {
        self.bulk_actions.push(action);
        self
    }
    pub fn row_action(mut self, action: Action) -> Self {
        self.row_actions.push(action);
        self
    }
    /// Sort by `column`, descending when `desc`.
    pub fn sort(mut self, column: &str, desc: bool) -> Self {
        self.default_sort = (column.into(), desc);
        self
    }
    pub fn per_page(mut self, per_page: u64) -> Self {
        self.per_page = per_page.clamp(1, 200);
        self
    }
}
