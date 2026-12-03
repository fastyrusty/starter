# Storage contracts

These rules keep the data portable between SQLite (default) and PostgreSQL, and readable by
other tools (backups, exports, a future API).

| Kind | Column type | Format | Produced by |
|---|---|---|---|
| Primary key | `TEXT PRIMARY KEY` | ULID, 26 chars, sortable by creation time (`01M8Z2F326RMQZTZ6DK2JQADCG`) | `admin::util::new_id()` |
| Timestamps | `TEXT NOT NULL` | ISO-8601 UTC, seconds, `Z` suffix: `2026-12-04T10:30:00Z` | `admin::util::now()` |
| Date | `TEXT` | `YYYY-MM-DD` | `date` fields |
| Date-time | `TEXT` | `YYYY-MM-DDTHH:MM:SSZ` | `datetime` fields (input without zone is taken as UTC) |
| Integer, boolean | `BIGINT` | booleans are `0`/`1` | `number`, `boolean` fields |
| Money | `BIGINT` | minor units (cents) in a `*_cents` column, currency code in a sibling `currency` column | `money` fields accept `12.50`, `1,250.50`, `1 250,50` |
| JSON | `TEXT` | compact JSON | `json` and `relation_many` fields (`["id1","id2"]`) |
| Foreign key | `TEXT REFERENCES t (id)` | ULID | `relation` fields |

Every table has `id`, `created_at`, `updated_at`. Text fields left empty are stored as `''`,
other empty fields as `NULL`.

## Migrations

`database/sql/*.sql` holds plain SQL; each file has a Rust migration in
`database/migrations/` that runs it with `admin::migrate::run_sql`, which splits on `;` +
newline and skips `--` comment lines. The admin crate ships its own tables in
`crates/admin/database/` (`admin_users`, `content_types`, `content_records`, `media`).
Laravel Rust records applied migrations, so each file runs once; add new files for changes.

Avoid: `AUTOINCREMENT`, `INTEGER PRIMARY KEY` rowids, `datetime('now')`, `json_extract`,
`BOOLEAN`, `REAL` for money, SQLite `ON CONFLICT` upserts in schema.

## Content types

`content_types.fields_json` is a JSON array of field definitions (the same `Field` struct the
code uses: `name`, `label`, `type`, `required`, `options`, `relation`, ...).
`content_records` stores one row per record: `type_id`, `title`, `slug`, `status` (mirrored
for listing and lookup) and the full document in `data_json`.

## PostgreSQL

The same migrations and queries run on PostgreSQL (checked by the `postgres` CI job with
`scripts/smoke.sh` for every preset). Build with the driver and point the app at a database:

```sh
cargo build --locked --release --features laravel-rust/database-postgres,fasty-admin/postgres
DB_CONNECTION=postgres DATABASE_URL=postgres://user:pass@127.0.0.1/site ./target/release/site
```

Sessions use the same `sessions` table on both drivers.
