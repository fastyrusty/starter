//! Unified system tables shared identically by fastyrusty/starter (Rust) and fastygo/laravel-starter (Go):
//! sessions (with user_id TEXT NULL), users, and api_tokens.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sessions", |table| {
            table.text("id").primary();
            table.text("user_id").nullable().index();
            table.text("ip_address").nullable();
            table.text("user_agent").nullable();
            table.long_text("payload");
            table.timestamp("last_activity").index();
        })
        .await?;

    tx.schema()
        .create("users", |table| {
            table.text("id").primary();
            table.text("email").unique();
            table.text("name").default("");
            table.text("role").default("editor");
            table.text("provider").default("local");
            table.text("external_id").nullable().unique();
            table.text("password_hash").nullable();
            table.text("created_at");
            table.text("updated_at");
        })
        .await?;

    tx.schema()
        .create("api_tokens", |table| {
            table.text("id").primary();
            table.text("name");
            table.text("token_hash").unique();
            table.text("scopes").default("");
            table.text("user_id").nullable();
            table.text("last_used_at").nullable();
            table.text("expires_at").nullable();
            table.text("created_at");
        })
        .await
}
