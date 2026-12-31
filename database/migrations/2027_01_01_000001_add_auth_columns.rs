//! Additive auth columns for users (email_verified_at, two_factor) and api_tokens
//! (tenant_id + index, revoked_at), all TEXT NULL. Mirrored 1:1 in fastygo/laravel-starter.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.text("email_verified_at").nullable();
            table.text("two_factor").nullable();
        })
        .await?;

    tx.schema()
        .alter("api_tokens", |table| {
            table.text("tenant_id").nullable();
            table.text("revoked_at").nullable();
            table.index("tenant_id");
        })
        .await
}
