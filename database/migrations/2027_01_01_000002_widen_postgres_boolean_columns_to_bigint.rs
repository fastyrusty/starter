//! Widen Entity v3 boolean columns from SMALLINT to BIGINT on PostgreSQL to match
//! fastygo/entity v3/field-types.json and tools/entity.py --sql postgres.
//! No-op on SQLite (INTEGER) and idempotent on fresh PostgreSQL databases;
//! mirrored 1:1 in fastygo/laravel-starter.

use laravel::db::{AssertSqlSafe, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    if !format!("{:?}", tx.driver())
        .to_ascii_lowercase()
        .contains("postgres")
    {
        return Ok(());
    }
    for (table, column) in [
        ("site_settings", "shop_enabled"),
        ("posts", "featured"),
        ("menu_items", "open_in_new_tab"),
    ] {
        let sql = format!("ALTER TABLE \"{table}\" ALTER COLUMN \"{column}\" TYPE BIGINT");
        tx.query(AssertSqlSafe(sql)).statement().await?;
    }
    Ok(())
}
