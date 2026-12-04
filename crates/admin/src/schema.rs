//! Declarative building blocks: fields (forms), columns and filters (tables), actions.
//!
//! The same [`Field`] type describes a static resource's form and a runtime content type's
//! schema, so both share rendering and validation. Fields serialize to JSON (`content_types.fields_json`).

use serde::{Deserialize, Serialize};

/// Every field type the panel knows. Adding one: see `.cursor/skills/add-field-type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    /// One line of text.
    #[default]
    Text,
    /// An email address.
    Email,
    /// An `http(s)` URL.
    Url,
    /// Several lines of text.
    Textarea,
    /// Markdown source, rendered with the `markdown` filter on public pages.
    Markdown,
    /// An integer or decimal.
    Number,
    /// Integer minor units (cents) in the database; the form shows `12.34`.
    Money,
    /// One of fixed `options`.
    Select,
    /// One id of another table/content type.
    Relation,
    /// A JSON array of ids of another table/content type.
    RelationMany,
    /// Stored as 0/1.
    Boolean,
    /// `YYYY-MM-DD`.
    Date,
    /// ISO-8601 UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    Datetime,
    /// A path from the media library (`/media/...`) or an absolute URL.
    Image,
    /// A path from the media library.
    File,
    /// `[a-z0-9-]+`, filled from `source` when left empty.
    Slug,
    /// Any JSON document, stored as text.
    Json,
    /// A `#rrggbb` color.
    Color,
}

impl FieldType {
    /// Every field type, in the order the types form lists them.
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

    /// The snake_case name stored in content type schemas.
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

    /// The type with this snake_case name.
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

/// An option of a select field or filter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// Stored value.
    pub value: String,
    /// Shown label.
    pub label: String,
}

impl Choice {
    /// An option with this value and label.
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
    /// Whether `target` is a content type slug instead of a table.
    #[serde(default)]
    pub content_type: bool,
}

/// One form field: name, type and validation rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct Field {
    /// Column (or content field) name.
    pub name: String,
    /// Label (default: the name, humanized).
    pub label: String,
    /// What kind of input and value this is.
    #[serde(rename = "type", default)]
    pub kind: FieldType,
    /// Must not be empty.
    #[serde(default)]
    pub required: bool,
    /// Help text under the input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// Placeholder text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Options of a select field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Choice>,
    /// Target of a relation field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relation: Option<Relation>,
    /// For slugs: the field to derive the slug from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Minimum for numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// Maximum for numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// Maximum length of text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
    /// Must be unique in the table.
    #[serde(default)]
    pub unique: bool,
    /// Value of a new record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    /// Take the full form width.
    #[serde(default)]
    pub wide: bool,
}

macro_rules! field_ctor {
    ($($fn:ident => $kind:ident),* $(,)?) => {
        $(
            #[doc = concat!("A `", stringify!($kind), "` field named `name`.")]
            pub fn $fn(name: &str) -> Self {
                Self::new(name, FieldType::$kind)
            }
        )*
    };
}

impl Field {
    /// A field of any type.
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

    /// A select field with these options.
    pub fn select(name: &str, options: Vec<Choice>) -> Self {
        Self {
            options,
            ..Self::new(name, FieldType::Select)
        }
    }

    /// A slug field filled from `source` when left empty.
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

    /// Several ids of another table, shown by its `label` column.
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

    /// Set the label.
    pub fn label(mut self, label: &str) -> Self {
        self.label = label.to_owned();
        self
    }
    /// Require a value.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
    /// Set the help text.
    pub fn help(mut self, help: &str) -> Self {
        self.help = Some(help.to_owned());
        self
    }
    /// Set the placeholder.
    pub fn placeholder(mut self, text: &str) -> Self {
        self.placeholder = Some(text.to_owned());
        self
    }
    /// Limit text length.
    pub fn max_length(mut self, max: usize) -> Self {
        self.max_length = Some(max);
        self
    }
    /// Minimum number.
    pub fn min(mut self, min: f64) -> Self {
        self.min = Some(min);
        self
    }
    /// Maximum number.
    pub fn max(mut self, max: f64) -> Self {
        self.max = Some(max);
        self
    }
    /// Require a unique value.
    pub fn unique(mut self) -> Self {
        self.unique = true;
        self
    }
    /// Take the full form width.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
    /// Value of a new record.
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

/// The fields of a create/edit form.
#[derive(Clone, Debug, Default)]
pub struct Form {
    /// Fields in display order.
    pub fields: Vec<Field>,
}

impl Form {
    /// An empty form.
    pub fn new() -> Self {
        Self::default()
    }
    /// Add a field.
    pub fn field(mut self, field: Field) -> Self {
        self.fields.push(field);
        self
    }
    /// Add fields.
    pub fn fields(mut self, fields: impl IntoIterator<Item = Field>) -> Self {
        self.fields.extend(fields);
        self
    }
    /// The field with this name.
    pub fn get(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }
}

/// How a list column shows its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnType {
    /// Plain text.
    Text,
    /// A colored badge (`tones`).
    Badge,
    /// Yes/no.
    Boolean,
    /// Minor units as money.
    Money,
    /// A date.
    Date,
    /// A thumbnail.
    Image,
    /// The label of the related record.
    Relation,
    /// A number.
    Number,
}

/// One column of a resource's list table.
#[derive(Clone, Debug, Serialize)]
pub struct Column {
    /// Column name.
    pub name: String,
    /// Header label.
    pub label: String,
    /// How the value is shown.
    pub kind: ColumnType,
    /// Clickable header sorts by it.
    pub sortable: bool,
    /// Included in the search box.
    pub searchable: bool,
    /// Badge tones by value: `[("won", "success")]`.
    pub tones: Vec<(String, String)>,
    /// For relation columns: table and label column.
    pub relation: Option<Relation>,
    /// Column with the currency for money (default: `currency`).
    pub currency_column: Option<String>,
}

impl Column {
    /// A column of any kind.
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
    /// A text column.
    pub fn text(name: &str) -> Self {
        Self::new(name, ColumnType::Text)
    }
    /// A badge column.
    pub fn badge(name: &str) -> Self {
        Self::new(name, ColumnType::Badge)
    }
    /// A yes/no column.
    pub fn boolean(name: &str) -> Self {
        Self::new(name, ColumnType::Boolean)
    }
    /// A money column.
    pub fn money(name: &str) -> Self {
        Self::new(name, ColumnType::Money)
    }
    /// A number column.
    pub fn number(name: &str) -> Self {
        Self::new(name, ColumnType::Number)
    }
    /// A date column.
    pub fn date(name: &str) -> Self {
        Self::new(name, ColumnType::Date)
    }
    /// An image thumbnail column.
    pub fn image(name: &str) -> Self {
        Self::new(name, ColumnType::Image)
    }
    /// The `label` column of the related `table` row.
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
    /// Set the header label.
    pub fn label(mut self, label: &str) -> Self {
        self.label = label.to_owned();
        self
    }
    /// Allow sorting by this column.
    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }
    /// Include in search.
    pub fn searchable(mut self) -> Self {
        self.searchable = true;
        self
    }
    /// Badge tones by value: `[("won", "success")]`.
    pub fn tones(mut self, tones: &[(&str, &str)]) -> Self {
        self.tones = tones
            .iter()
            .map(|(v, t)| ((*v).to_owned(), (*t).to_owned()))
            .collect();
        self
    }
}

/// A select filter above the list.
#[derive(Clone, Debug, Serialize)]
pub struct Filter {
    /// Column filtered on.
    pub name: String,
    /// Label.
    pub label: String,
    /// Options.
    pub options: Vec<Choice>,
}

impl Filter {
    /// Filter on one of these options.
    pub fn select(name: &str, options: Vec<Choice>) -> Self {
        Self {
            name: name.to_owned(),
            label: humanize(name),
            options,
        }
    }
    /// Filter on a 0/1 column.
    pub fn boolean(name: &str) -> Self {
        Self::select(name, choices(&[("1", "Yes"), ("0", "No")]))
    }
}

/// What a bulk or row action does.
#[derive(Clone, Debug)]
pub enum ActionKind {
    /// Delete the selected records (admins only).
    Delete,
    /// Set `column` to `value` on every selected record.
    Set {
        /// Column to set.
        column: String,
        /// Value to set.
        value: serde_json::Value,
    },
}

/// A bulk or row action on records.
#[derive(Clone, Debug, Serialize)]
pub struct Action {
    /// Name in the action URL.
    pub name: String,
    /// Button label.
    pub label: String,
    /// Asks for confirmation and looks dangerous.
    pub destructive: bool,
    /// What it does.
    #[serde(skip)]
    pub kind: ActionKind,
}

impl Action {
    /// The default "Delete selected" bulk action.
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

/// A resource's list page: columns, filters, actions, sort, paging.
#[derive(Clone, Debug)]
pub struct Table {
    /// Columns in order.
    pub columns: Vec<Column>,
    /// Filters above the list.
    pub filters: Vec<Filter>,
    /// Actions on selected rows (default: delete).
    pub bulk_actions: Vec<Action>,
    /// Actions on one row.
    pub row_actions: Vec<Action>,
    /// `(column, descending)`; default newest first.
    pub default_sort: (String, bool),
    /// Rows per page (1–200, default 20).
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
    /// A table with the default delete action and sort.
    pub fn new() -> Self {
        Self::default()
    }
    /// Add a column.
    pub fn column(mut self, column: Column) -> Self {
        self.columns.push(column);
        self
    }
    /// Add a filter.
    pub fn filter(mut self, filter: Filter) -> Self {
        self.filters.push(filter);
        self
    }
    /// Add a bulk action.
    pub fn bulk(mut self, action: Action) -> Self {
        self.bulk_actions.push(action);
        self
    }
    /// Add a row action.
    pub fn row_action(mut self, action: Action) -> Self {
        self.row_actions.push(action);
        self
    }
    /// Sort by `column`, descending when `desc`.
    pub fn sort(mut self, column: &str, desc: bool) -> Self {
        self.default_sort = (column.into(), desc);
        self
    }
    /// Rows per page (clamped to 1–200).
    pub fn per_page(mut self, per_page: u64) -> Self {
        self.per_page = per_page.clamp(1, 200);
        self
    }
}
