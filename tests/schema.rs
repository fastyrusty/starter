//! The migrations are written with the schema builder; this pins what they must produce on every
//! engine: ULID `TEXT` keys, ISO-8601 `TEXT` timestamps, `BIGINT`-style counters, and the foreign
//! key actions the presets rely on (cascade for children, set null for optional references).
//! Tables of presets that are not compiled in (single-preset exports) are skipped.

use laravel::db::{self, schema::ReferentialAction};
use laravel::testing::prelude::*;

use ReferentialAction::{Cascade, SetNull};

/// (table, column, referenced table, action on delete)
const FOREIGN_KEYS: &[(&str, &str, &str, ReferentialAction)] = &[
    ("content_records", "type_id", "content_types", Cascade),
    ("contacts", "company_id", "companies", SetNull),
    ("deals", "company_id", "companies", SetNull),
    ("deals", "contact_id", "contacts", SetNull),
    ("board_columns", "board_id", "boards", Cascade),
    ("tasks", "board_id", "boards", Cascade),
    ("tasks", "column_id", "board_columns", Cascade),
    ("posts", "category_id", "categories", SetNull),
    ("comments", "post_id", "posts", Cascade),
    ("cases", "service_id", "services", SetNull),
    ("products", "category_id", "product_categories", SetNull),
    ("order_items", "order_id", "orders", Cascade),
    ("order_items", "product_id", "products", SetNull),
];

/// (table, unique column set)
const UNIQUES: &[(&str, &[&str])] = &[
    ("admin_users", &["email"]),
    ("admin_users", &["external_id"]),
    ("content_types", &["slug"]),
    ("content_records", &["type_id", "slug"]),
    ("media", &["path"]),
    ("settings", &["name"]),
    ("posts", &["slug"]),
    ("products", &["slug"]),
    ("orders", &["number"]),
    ("pages", &["slug"]),
];

fn app() -> Application {
    app::testing::create()
}

#[laravel::test(app = app)]
async fn keys_and_timestamps_are_text_and_counters_are_integers(_app: Application) {
    let connection = db::default_connection().unwrap();
    let tables = connection.schema().tables().await.unwrap();
    let mut checked = 0;
    for table in tables
        .iter()
        .filter(|t| !matches!(t.name.as_str(), "migrations" | "sessions"))
    {
        for column in connection
            .schema()
            .columns(table.name.clone())
            .await
            .unwrap()
        {
            let kind = column.type_name.to_lowercase();
            let name = format!("{}.{}", table.name, column.name);
            match column.name.as_str() {
                "id" | "created_at" | "updated_at" => assert_eq!(kind, "text", "{name}"),
                _ => assert!(
                    matches!(kind.as_str(), "text" | "integer" | "bigint"),
                    "{name} has an unexpected type {kind}"
                ),
            }
            checked += 1;
        }
    }
    assert!(checked > 50, "only {checked} columns inspected");
}

#[laravel::test(app = app)]
async fn foreign_keys_have_the_expected_delete_actions(_app: Application) {
    let connection = db::default_connection().unwrap();
    for (table, column, referenced, action) in FOREIGN_KEYS {
        if !connection.schema().has_table(*table).await.unwrap() {
            continue;
        }
        let keys = connection.schema().foreign_keys(*table).await.unwrap();
        let key = keys
            .iter()
            .find(|k| k.columns == [column.to_string()])
            .unwrap_or_else(|| panic!("{table}.{column} has no foreign key"));
        assert_eq!(key.foreign_table, *referenced, "{table}.{column}");
        assert_eq!(key.on_delete, *action, "{table}.{column}");
    }
}

#[laravel::test(app = app)]
async fn unique_columns_are_unique(_app: Application) {
    let connection = db::default_connection().unwrap();
    for (table, columns) in UNIQUES {
        if !connection.schema().has_table(*table).await.unwrap() {
            continue;
        }
        let want: Vec<String> = columns.iter().map(ToString::to_string).collect();
        let indexes = connection.schema().indexes(*table).await.unwrap();
        assert!(
            indexes.iter().any(|i| i.unique && i.columns == want),
            "{table} has no unique index on {columns:?}"
        );
    }
}
