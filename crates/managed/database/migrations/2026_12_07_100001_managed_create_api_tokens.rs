// Managed add-on: API tokens. Hashes only (SHA-256 of the secret); `prefix` is the lookup key.
// Registered only on a managed project, so an unmanaged SQLite database never has this table.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("api_tokens", |table| {
            table.text("id").primary();
            table.text("name");
            table.text("prefix").unique();
            table.text("token_hash");
            table.text("scopes").default("[]");
            table.text("expires_at");
            table.text("revoked_at").nullable();
            table.text("last_used_at").nullable();
            table.text("created_at");
        })
        .await
}
