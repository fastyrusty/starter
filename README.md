# fastyrusty/starter

Single-binary CMS & API starter built on **Laravel Rust** (`laravel-rust 0.5.0`) and **`smarty-cab/entity` v3** (`urn:smarty-cab:entity:3`).

`fastyrusty/starter` is the **reference implementation**; `fastygo/laravel-starter` mirrors it 1:1 over the **exact same SQLite or PostgreSQL database** without migration. See [`docs/parity.md`](docs/parity.md).

## Highlights

- **Real SQL tables & columns:** Driven by embedded `entity/starter-cms.entity.json` (14 collections + 1 join table `post_tags`, 98 fields).
- **Canonical Fingerprint v3:** `3:ce34d2f6db625210ab7b8acc4fdfc582e0b1d0e87eef3dd11f999340be3c8b7f`
- **`bind()` & Drift Detection:** Checks `_entity_meta` and live SQL tables/columns on `/healthz`, `/api/v1/entity/status`, `/admin`, and `entity:bind`.
- **Unified System Schema:** `users`, `sessions` (`user_id TEXT NULL`), and `api_tokens` shared 1:1 with Go.
- **Explicit-Only PII Scopes:** Default agent tokens get `collections:read,collections:write`. `orders:read`, `users:read`, `tokens:write`, `leads:read`/`leads:write`, and `orders:write` must be explicitly granted. Password hashes are never exposed.
- **Native JSON-RPC 2.0 MCP:** `POST /mcp` exposes Entity v3 model, drift status, and scoped collection CRUD.
- **Optional Headless Mode:** `cargo build --features headless` strips `/admin` while keeping public SSR, REST API, and `/mcp`.

## Quick Start

```bash
cargo run -- migrate
cargo run -- seed
cargo run -- entity:fingerprint
cargo run -- entity:bind
cargo run -- serve
```

## Builds & Checks

```bash
cargo test --workspace
cargo clippy --no-deps --all-targets -- -D warnings
cargo build --features headless
cargo build --features postgres
```
