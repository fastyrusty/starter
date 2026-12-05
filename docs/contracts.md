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

Every migration is Rust code on the Laravel Rust **schema builder** (`tx.schema().create(..)` /
`alter(..)`, see `docs/schema.md` of `laravel-rust`); the builder emits the DDL for the active
engine, so there is no hand-written SQL in the repository. Migrations live in
`database/migrations/` (one file per preset plus `site`); the admin crate ships its own in
`crates/admin/database/migrations/` (`admin_users`, `content_types`, `content_records`, `media`).
Laravel Rust records applied migrations, so each file runs once; add new files for changes.

The column conventions of the table above are two helpers in `admin::migrate`, so a migration
reads like a Laravel one:

```rust
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("posts", |table| {
            id(table);                                   // text("id").primary()
            table.text("title");
            table.text("slug").unique();
            table.text("category_id").nullable();
            table.big_integer("featured").default(0);
            timestamps(table);                           // text("created_at"), text("updated_at")
            table.foreign(["category_id"]).references("categories", ["id"]).null_on_delete();
            table.index(["status", "published_at"]).name("posts_status_published_index");
        })
        .await
}
```

| Contract | Builder call |
|---|---|
| ULID key | `admin::migrate::id(table)` (`text("id").primary()`) |
| ISO timestamps | `admin::migrate::timestamps(table)`; other dates `text(..)` |
| Counters, booleans, money | `big_integer(..)`, with `.default(0)` where the column has one |
| JSON | `text(..)` with a JSON `.default("[]")` / `.default("{}")` |
| Foreign key | `text("x_id")` (`.nullable()`), then `table.foreign(["x_id"]).references("t", ["id"])` with `.cascade_on_delete()` for children and `.null_on_delete()` for optional references |
| Unique, index | `.unique()` on the column, `table.unique([..])` / `table.index([..])` (unique indexes are named `{table}_{columns}_unique`; other indexes keep an explicit `.name(..)`) |

Do **not** use the typed helpers `ulid()`, `foreign_ulid()`, `timestamp()`, `timestamps()`,
`id()` or `string()` here: they create `char(26)`, `timestamp`, auto-increment or `varchar`
columns, and the queries (`admin::store`, `data::insert`) bind ULID and ISO strings as text.

**Hand-written SQL.** None. Nothing in the starter needs raw DDL; if a future change does
(a feature the builder lacks), put it in its own migration with `tx.query(..)`, and add a row
below with the reason and the engines it was checked on.

| Migration | Raw SQL | Why |
|---|---|---|
| (none) | | |

**Known, harmless differences between engines** (checked by dumping both schemas):
`big_integer` is declared `integer` on SQLite (SQLite integers are always 64-bit) and `bigint`
on PostgreSQL; the `sessions` table belongs to the framework and is created by it, not by a
migration here. `tests/schema.rs` pins the text/integer column types, the foreign-key delete
actions and the unique indexes on whatever engine the tests run on.

Avoid: `AUTOINCREMENT`, `INTEGER PRIMARY KEY` rowids, `datetime('now')`, `json_extract`,
`BOOLEAN`, `REAL` for money, SQLite `ON CONFLICT` upserts in schema.

## Content types

`content_types.fields_json` is a JSON array of field definitions (the same `Field` struct the
code uses: `name`, `label`, `type`, `required`, `options`, `relation`, ...).
`content_records` stores one row per record: `type_id`, `title`, `slug`, `status` (mirrored
for listing and lookup) and the full document in `data_json`.

## PostgreSQL

The same builder migrations and queries run on PostgreSQL (checked by the `postgres` CI job with
`scripts/smoke.sh` for every preset). Build with the driver and point the app at a database:

```sh
cargo build --locked --release --features laravel-rust/database-postgres,fasty-admin/postgres
DB_CONNECTION=postgres DATABASE_URL=postgres://user:pass@127.0.0.1/site ./target/release/site
```

Sessions use the same `sessions` table on both drivers.
