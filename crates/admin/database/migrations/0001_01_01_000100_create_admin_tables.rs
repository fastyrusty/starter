// fasty-admin core schema: admin users, runtime content types and records, media library.

use laravel::db::AnyTransaction;

use crate::migrate::{id, timestamps};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("admin_users", |table| {
            id(table);
            table.text("email").unique();
            table.text("name").default("");
            table.text("role").default("editor");
            table.text("provider").default("local");
            table.text("external_id").nullable().unique();
            table.text("password_hash").nullable();
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("content_types", |table| {
            id(table);
            table.text("slug").unique();
            table.text("name");
            table.text("description").default("");
            table.text("icon").default("database");
            table.text("fields_json").default("[]");
            timestamps(table);
        })
        .await?;

    tx.schema()
        .create("content_records", |table| {
            id(table);
            table.text("type_id");
            table.text("title").default("");
            table.text("slug").nullable();
            table.text("status").default("draft");
            table.text("data_json").default("{}");
            timestamps(table);

            table.foreign(["type_id"]).references("content_types", ["id"]).cascade_on_delete();
            table.index(["type_id", "status"]).name("content_records_type_status_index");
            table.unique(["type_id", "slug"]).name("content_records_type_slug_unique");
        })
        .await?;

    tx.schema()
        .create("media", |table| {
            id(table);
            table.text("path").unique();
            table.text("original_name").default("");
            table.text("mime").default("");
            table.big_integer("size").default(0);
            table.text("alt").default("");
            table.text("created_at");
        })
        .await
}
