# Parity with the Go twin

[fastygo/laravel-starter](https://github.com/fastygo/laravel-starter) is this starter on Laravel
for Go. **Both starters keep the same features and the same storage contract**; a change that
lands in one is either made in the other or recorded below as a difference. The framework gaps
of each side live in `docs/laravel-rust-gaps.md` and the Go repository's `docs/laravel-go-gaps.md`.

## What stays the same

| Area | Contract |
|---|---|
| Presets | `corporate`, `blog`, `shop`, `crm`, `kanban`, same data model and demo seeds |
| Admin | Filament-style panel with resources, forms, tables, runtime content types, media library, roles `admin` and `editor` |
| Storage | ULID `TEXT` keys, ISO-8601 UTC `TEXT` timestamps, integer money in `*_cents`, JSON as `TEXT` (`docs/contracts.md`) |
| Schema | The **schema builder** of each framework, never hand-written DDL: `tx.schema().create(..)` in Rust (laravel-rust 0.2.0), `Schema().Create(..)` with `db.Blueprint` in Go (laravel/go v0.2.0). Same tables, columns, defaults, uniques, indexes and foreign keys (cascade for children, set null for optional references) on SQLite and PostgreSQL |
| Databases | SQLite by default, PostgreSQL by `DB_CONNECTION=postgres`; every preset smoke-tested on both in CI |
| UI | UI8Kit primitives, shadcn tokens, Tailwind v4, ui8px gate |
| Repository | CHANGELOG, security policy, releasing notes, agent rules and skills |

## How the schema is kept equal

- Column conventions are the same names in both: `id` (text primary key), `created_at`,
  `updated_at` (text), counters `big_integer`. In Rust they are two helpers
  (`admin::migrate::{id, timestamps}`); do not use the builder's typed `ulid`/`timestamps`/`id`.
- A schema change is a new migration in both repositories, in the same commit window.
- To compare: migrate a fresh SQLite file and a fresh PostgreSQL database and dump tables, column
  types, nullability, defaults, primary keys, unique and plain indexes and foreign keys with their
  delete actions. `tests/schema.rs` pins the same facts on whatever engine the tests run on.
  Known harmless differences: the builder names unique indexes `{table}_{column}_unique`; SQLite
  declares integers as `integer`; the framework owns the `sessions` table.

## Known differences

| Topic | Rust | Go |
|---|---|---|
| Admin password column | `password_hash` | `password` (the Go auth guard reads that name) |
| Order number prefix | `FR-` | `FG-` |
| Single-preset export, Dockerfile, HTML snapshot tests | yes | not yet |
| OIDC sign-in | not yet (`ADMIN_AUTH=oidc` answers 501) | not yet (501) |

Update this file whenever one of these changes.
