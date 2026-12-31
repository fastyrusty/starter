# Parity: fastyrusty/starter (Rust) ↔ fastygo/laravel-starter (Go)

**Source of truth:** `fastygo/entity` v3 (`urn:smarty-cab:entity:3`, embedded `entity/starter-cms.entity.json`).
**Canonical fingerprint v3:** `3:ce34d2f6db625210ab7b8acc4fdfc582e0b1d0e87eef3dd11f999340be3c8b7f`
**Reference implementation:** `fastyrusty/starter` (Rust). Every change lands in Rust first and is mirrored 1:1 in `fastygo/laravel-starter` (Go) in the same session. This file is kept **byte-identical** in both repositories.

---

## Shared Database Compatibility (Zero-Migration Handoff)

Both starters run over the **exact same SQLite or PostgreSQL database** without any migration or conversion step:

| Layer | SQLite | PostgreSQL | Parity |
|---|---|---|---|
| System table `users` | `id TEXT PRIMARY KEY` (uppercase Crockford Base32 ULID), `email TEXT UNIQUE`, `name`, `role`, `provider`, `external_id`, `password_hash`, `remember_token` (nullable), `email_verified_at` (nullable), `two_factor` (nullable), `created_at`, `updated_at` | Identical column names & `TEXT` types | 1:1 |
| System table `sessions` | `id TEXT PRIMARY KEY`, `user_id TEXT NULL` (indexed), `ip_address`, `user_agent`, `payload`, `last_activity` (indexed) | Identical (`user_id TEXT NULL`, no `BIGINT` vs `TEXT` mismatch) | 1:1 |
| System table `api_tokens` | `id TEXT PRIMARY KEY`, `name`, `token_hash TEXT UNIQUE`, `scopes`, `user_id`, `tenant_id` (nullable, indexed), `last_used_at`, `expires_at`, `revoked_at` (nullable), `created_at` | Identical | 1:1 |
| Entity v3 metadata `_entity_meta` | Singleton row `id = 1`: `model_name`, `version`, `fingerprint`, `model_json`, `applied_at` | Identical | 1:1 |
| Entity v3 domain tables | 14 collection tables + 1 join table (`post_tags`), 98 typed fields, deterministic index names `entity_idx_<sha256[:24]>`, SQLite `typeof(...) = 'integer'` CHECKs | 14 collection tables + 1 join table (`post_tags`), `ALTER TABLE ... ADD FOREIGN KEY`, identical column names & constraints | 1:1 |

---

## Feature & Endpoint Matrix

| Area | Rust (`fastyrusty/starter`) | Go (`fastygo/laravel-starter`) |
|---|---|---|
| Framework | `laravel-rust 0.7.0` (Axum/Tokio, MiniJinja, SQLite/PostgreSQL) | `go.laravel.com v0.2.0` (`net/http`, `html/template`, SQLite/PostgreSQL) |
| Entity v3 Engine | `crates/entity/` (`portable`, `model`, `ddl`, `validate`, `store`) | `internal/entity/` (`portable`, `model`, `ddl`, `validate`, `store`) |
| Embedded Model | `entity/starter-cms.entity.json` (`include_str!`) | `entity/starter-cms.entity.json` (`//go:embed`) |
| `bind()` + Drift Check | Verifies `_entity_meta.fingerprint` + live tables & columns; `/healthz` returns `503` on drift | Identical |
| Health & Entity API | `GET /healthz`, `GET /api/v1/entity/model`, `GET /api/v1/entity/status` | Identical |
| Collections REST API | `GET/POST /api/v1/collections/{collection}`, `GET/PUT/PATCH/DELETE /api/v1/collections/{collection}/{id}` with `If-Match` optimistic locking (`409 Conflict`) | Identical |
| Users & Tokens API | `GET /api/v1/users`, `GET /api/v1/users/{id}` (`users:read`, never exposes `password_hash`); `POST/DELETE /api/v1/tokens` (`tokens:write`) | Identical |
| Native MCP Endpoint | `POST /mcp` (JSON-RPC 2.0: `initialize`, `tools/list`, `tools/call` for `entity_model`, `entity_status`, `collection_*`) | Identical |
| Scope Security | Default agent scopes: `collections:read`, `collections:write`. Explicit-only PII/privileged scopes: `orders:read`, `users:read`, `tokens:write`, `leads:read`, `leads:write`, `orders:write` | Identical |
| Public SSR Views | `/`, `/blog`, `/blog/{slug}`, `/pages/{slug}`, `/shop`, `/shop/{slug}`, `/contact` (`POST /contact` → `leads`) | Identical |
| Schema-Driven Admin | `/admin` (dashboard with `bind()` + fingerprint + 14 collection counts, CRUD forms for all collections) | Identical |
| Headless Build | `cargo build --features headless` (compiles out `/admin`) | `go build -tags headless` (compiles out `/admin`) |
| CLI Commands | `entity:fingerprint`, `entity:ddl [sqlite\|postgres]`, `entity:bind`, `admin:user`, `token:create`, `migrate`, `seed` | `entity:fingerprint`, `entity:ddl [sqlite\|postgres]`, `entity:bind`, `admin:user`, `token:create`, `migrate`, `db:seed` |
| UI Kit | UI8Kit CSS/JS (8+4 spacing), MiniJinja templates | UI8Kit CSS/JS (8+4 spacing), `html/template` |

---

## Removed Legacy Dependencies

Both repositories have completely dropped:
- `ui8kit/contract` (replaced by `fastygo/entity` v3)
- `fastygo/codex`
- `buildytech/mcp` / `buildy-mcp` (replaced by native Entity v3 JSON-RPC 2.0 `/mcp`)
- Legacy `content_types` / `content_records` EAV tables and compile-time presets
