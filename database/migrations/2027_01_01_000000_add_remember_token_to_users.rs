//! users.remember_token TEXT NULL for "remember me" sessions. A separate additive
//! migration so existing databases upgrade in place; mirrored 1:1 in fastygo/laravel-starter.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.text("remember_token").nullable();
        })
        .await
}
