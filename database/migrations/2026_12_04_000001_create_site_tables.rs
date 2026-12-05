use admin::migrate::{id, timestamps};
use laravel::db::AnyTransaction;

// Site-wide settings (all presets).
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("settings", |table| {
            id(table);
            table.text("name").unique();
            table.text("value").default("");
            timestamps(table);
        })
        .await
}
