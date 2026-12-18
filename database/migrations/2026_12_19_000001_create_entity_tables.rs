//! Entity v3 (urn:smarty-cab:entity:3) schema migration: real SQL tables, columns,
//! join tables, CHECK constraints, indexes, and _entity_meta.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    entity::migrate_in_tx(tx, entity::embedded_model()).await
}
