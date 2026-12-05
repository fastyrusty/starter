//! Column conventions for migrations written with the Laravel Rust schema builder.
//!
//! Every table keeps the portable layout the admin panel and the presets read: a ULID `TEXT`
//! primary key and ISO-8601 UTC `TEXT` timestamps (see `docs/contracts.md`). The builder turns
//! these into the right DDL on SQLite and PostgreSQL, so migrations contain no raw SQL.

use laravel::db::schema::Blueprint;

/// The `id` column: a ULID as `TEXT PRIMARY KEY` (generate values with [`crate::util::new_id`]).
pub fn id(table: &mut Blueprint) {
    table.text("id").primary();
}

/// The `created_at` and `updated_at` columns: `TEXT NOT NULL`, ISO-8601 UTC from
/// [`crate::util::now`].
pub fn timestamps(table: &mut Blueprint) {
    table.text("created_at");
    table.text("updated_at");
}
