# Laravel Rust 0.7.0: gaps and workarounds

Things the starter works around. Re-check them when upgrading `laravel-rust`.

Last re-check: upgrade 0.5.0 → **0.7.0** (2026-12-27), including the changes in 0.6.0. The *Status in 0.7.0* column records how
each gap was verified against the `laravel-rust 0.7.0` crate source and live builds/tests. No previously open gap was closed by
0.6.0 or 0.7.0; building without a database driver now reports a clearer error.

| Gap | Workaround here | Status in 0.7.0 |
|---|---|---|
| App views (`resources/views`) and `public/` are read from disk by default | Templates and CSS/JS are embedded with `laravel::embed!`: view namespaces (`site::`, `ui::`) and `routing().assets("ui", ..)` served at `/vendor/ui/...` | still present (embed model unchanged); verified against 0.7.0 |
| The CLI has no hook to run migrations before `serve` | `boot.rs` re-runs the binary with `migrate` and `seed` before serving when invoked with no subcommand; `deploy/site.service` runs `site migrate --force` as an explicit `ExecStartPre` release step | still present (`Serve` in `src/foundation/commands.rs` only accepts `--host` and `--port`); verified against 0.7.0 |
| `Application::run()` parses `std::env::args` itself, so custom flags would be rejected | `boot.rs` turns `--port/--host/--data-dir` into environment variables, then runs Laravel with the remaining arguments | still present (`src/foundation/console.rs:65` reads `std::env::args_os()` directly); verified against 0.7.0 |
| No default data directory or generated `APP_KEY` for a downloaded binary | `boot.rs` picks a per-OS data dir, derives `DATABASE_URL`, and stores a random key in `$APP_DATA_DIR/app.key` | still present (`App.key` is `Option<String>` from `APP_KEY`, no default data dir); verified against 0.7.0 |
| The builder's typed columns (`ulid`, `timestamp`, `id`, `string`) do not match the starter's storage contract (ULID `TEXT` keys, ISO-8601 `TEXT` timestamps) | System tables use `text(..)` and Entity v3 (`crates/entity/src/ddl.rs`) generates deterministic SQLite/PostgreSQL DDL with `TEXT` ULID keys and ISO-8601 `TEXT` timestamps | still present in blueprint (`ulid()`/`foreign_ulid()` emit `varchar(26)` on PG, `text` on SQLite); Entity v3 DDL handles domain tables directly; verified against 0.7.0 |
| The model layer expects integer ids / its own auth guard | Entity v3 uses generic SQL (`crates/entity/src/store.rs`) with uppercase Crockford Base32 ULID `TEXT` ids (`ulid` crate, 1:1 with Go) and its own session/token auth (`src/auth.rs`, `src/tokens.rs`) | **partial in 0.7.0**: `Model::Key` supports `laravel::str::Ulid` (lowercase since 0.4.0), but the starter stays on schema-driven Entity v3 + uppercase ULID `TEXT` keys for Go parity |
| A package built without a database driver feature does not compile (the driver enums are empty) | `fasty-entity` has a default `sqlite` feature (`postgres` optional) | still present, **re-tested on 0.7.0**: `cargo check -p fasty-entity --no-default-features` fails with **one error** in `laravel-rust-core 0.7.0`: `enable a database driver feature: database-sqlite, database-postgres or database-mysql` (clearer diagnostic since 0.6.0; previously 39 errors) |
| `laravel::config()` returns a temporary; `section()` borrows it | Bind it first: `let config = laravel::config(); let s = config.section::<T>();` | still present (`laravel-rust-core-0.7.0/src/config/mod.rs:167`: `pub fn config() -> std::sync::Arc<Config>`) |
| View names must use dots (`site::blog.show`), not slashes | Documented in `AGENTS.md` and rules | still present; verified against 0.7.0 |
| A view data key named `attributes` hides the `attributes()` helper and fails rendering | Renamed (`specs`) and documented | still present; verified against 0.7.0 |
| MiniJinja imports are per template | Every template and include imports `ui::components` itself | still present; verified against 0.7.0 |
| Production rejects hosts other than `APP_URL` with 400 | `boot.rs` defaults `APP_ENV=local` for local runs; deploy docs say to set `APP_URL` in production | still present, **re-tested on 0.7.0** (`APP_ENV=production`, `APP_URL=http://example.com`): `Host: evil.test` → `400` on `/` and `/healthz`, `Host: example.com` → `200` |
| Content-type records cannot be filtered in SQL without JSON functions | Superseded by Entity v3: domain collections are real SQL tables with typed columns and deterministic indexes (`crates/entity/src/ddl.rs`) | **superseded in starter** (legacy EAV `content_records` removed in Entity v3); verified against 0.7.0 |
| No built-in image processing | Media are stored as uploaded | still present; verified against 0.7.0 |
| Framework error pages (404, 500) carry inline `<style>` | `deploy/Caddyfile.example` allows `style-src 'unsafe-inline'`; own pages use only the embedded CSS | **partial in 0.7.0**: `view::use_csp_nonce` / `view::csp_nonce` unchanged; error pages add `nonce="…"` only when app middleware registers a per-request nonce. Note: with `.api_prefix("")` in Entity v3, unknown URIs return JSON `{"message":"Not Found"}` (`404`) |
| The `web` group starts a session (cookie) on every public page | Accepted; documented in `deploy/README.md` | still present; verified against 0.7.0 |
| `vendor_asset()` returns an absolute URL with the request host (`http://<host>/vendor/…?id=…`) | Templates use `ui_asset()` / `asset_path()`, which keep only path and query and prepend `ASSET_URL` when set | still present in 0.7.0 (`laravel-rust-http-0.7.0/src/routing/url.rs:100` still uses `context.origin()`; `Assets::hash` is still `pub(crate)`) |
| `APP_ENV` defaults to `production` when unset | `boot.rs` sets `APP_ENV=local` when unset for local CLI runs; production deploys set `APP_ENV=production` explicitly | still present (`laravel-rust-core-0.7.0/src/config/app.rs:22`: `default = Environment::Production`) |
| No HTML sanitizer for user Markdown | `ui::markdown` = pulldown-cmark (raw HTML → text) + `ammonia` (safe tags, `http/https/mailto/tel` only, `rel="nofollow noopener noreferrer"`, `target="_blank"` on absolute links) | not provided by the framework; verified against 0.7.0 |
| `console.password()` needs a terminal; there is no "read a secret from stdin" for scripts | `admin:user` prompts when interactive, otherwise reads from stdin/env; passwords are never CLI arguments | still present (`laravel-rust-console-0.7.0/src/console/prompt.rs:912`) |
| The test app's `refresh_database()` refuses to run unless `APP_ENV=testing` | Production-only behaviour is unit-tested as pure functions instead of feature tests | still present; verified against 0.7.0 |
| `db::table` has no row locking (`SELECT … FOR UPDATE`) | Atomic conditional updates (`WHERE stock >= n`) or `lock_for_update()` in transactions | **resolved in 0.5.0**: `laravel-rust-database 0.7.0` (`src/db/builder.rs:659,681`) now provides `lock_for_update()` and `shared_lock()` (omitted automatically on SQLite, which has no row locks) |
| The route table lists middleware as type-name strings (`RouteInfo.middleware`), not values | Route tests match type-name suffixes if inspecting `RouteInfo` | still present (`laravel-rust-http-0.7.0/src/routing/table.rs:176`) |
| The framework registers `/_workflow/resume` (GET/POST) with no web middleware | Allow-listed as a framework route (signed workflow URLs; the starter defines no workflows) | still present (`laravel-rust-workflow-0.7.0/src/workflow/url.rs:23`) |
| `std::env::set_var` is `unsafe` in edition 2024 | The only `unsafe` in the starter, in `boot.rs` before any thread starts, `#[expect(unsafe_code)]`; workspace `unsafe_code = "deny"` | language rule, not the framework |


## Changed in 0.6.0–0.7.0 (not gaps, but visible to starter users)

| Change | What the starter did |
|---|---|
| `config::app::App` adds `asset_url: Option<String>` (0.7.0); other config and AI structs add fields (0.6.0) | No effect: the starter constructs none of these structs with exhaustive literals. |
| `.env` is exported into the process environment before the application is built (0.7.0) | `src/boot.rs` now loads `.env` before applying starter defaults, so `.env` values (including `APP_ENV`, `APP_DATA_DIR`, `APP_KEY`, `DATABASE_URL`) are not overridden. Precedence: CLI flags → process environment → `.env` → starter defaults. Empty `DATABASE_URL` falls back to the default SQLite file. Custom commands such as `seed` also see `.env`. Regression tests: `tests/boot_dotenv.rs`; in-process tests do not call `boot::prepare()`. |
| `ASSET_URL` applies at runtime to built Vite assets (0.7.0) | The starter embeds its CSS/JS and does not use Vite. `vendor_asset()` still returns an absolute request-host URL; `ui_asset()` / `asset_path()` keep the path and query and prepend `ASSET_URL` once. Verified without a prefix, with `/p/abc`, and with a CDN URL. |
| PostgreSQL `table.ip_address()` creates `inet` instead of `varchar(45)` (0.6.0) | No migration needed: `sessions.ip_address` is declared with `table.text("ip_address")`, keeping portable `TEXT` on SQLite and PostgreSQL for Go parity. |
| Framework login `attempt` and `validate` allow five attempts per minute (0.6.0) | No duplicate limiter: the starter has no custom login throttling. Its own `/admin/login` verifies credentials directly through `auth::verify_credentials()`, so the framework's built-in limit does not cover that route. |
| New plural/singular rules change some default model tables and resource route parameters (0.6.0) | No effect: Entity v3 defines its tables explicitly and the starter defines its routes explicitly. |

## Changed in 0.4.0–0.5.0 (not gaps, but visible to starter users)

| Change | What the starter did |
|---|---|
| Default in-memory cache store name `array` is rejected on boot (`use memory for the in-memory store`) | Updated `src/boot.rs` default `CACHE_STORE` from `"array"` to `"memory"` (matching `.env.example`, `deploy/site.env.example`, and `tests/entity_v3.rs`). |
| `laravel::str::Ulid` is now its own lowercase type (0.4.0), no longer a re-export of `ulid::Ulid` | No migration needed here: Entity v3 (`crates/entity/src/store.rs`) uses the `ulid` crate directly and stores uppercase Crockford Base32 `TEXT` keys (1:1 with `fastygo/laravel-starter`). Projects adopting `laravel-rust` ORM models with `laravel::str::Ulid` must normalize existing uppercase keys to lowercase. |
| `#[validate]` `one_of`/`not_one_of`/`contains`/`doesnt_contain` require array syntax (0.4.0); `RequestGuard::user` takes `&mut Request` | Not used by the starter (validation lives in `crates/entity/src/validate.rs`). |
| `config::app::App` adds `locale` and `fallback_locale` (0.5.0) | No effect: the starter does not construct `App` struct literals. |
| `queue::dispatch/bulk/chain` return `Option` (0.5.0); `Query::retry_on_lost_connection` removed (reconnect/retry is default); IPv6 rate limits use `/64` | No effect: the starter does not dispatch queue jobs or call `retry_on_lost_connection`. |

## Changed in 0.3.0 (not gaps, but visible to starter users)

| Change | What the starter did |
|---|---|
| CSRF token mismatches return `403` with `X-CSRF-Error: token-mismatch` instead of `419` | Documented; the Go twin still gets 419 from laravel/go 0.2.0. |
| `AnyTransaction` → `Transaction`, `AnyRow` → `Row`, `sqlx` removed | Migrations take `&mut Transaction<'_>`. |
| Session fixation: a store-backed session no longer adopts an ID from the cookie that is not in the store | Admin login calls `session.regenerate()`. |
| The server closes idle connections after 75 s (`SERVER_IDLE_TIMEOUT`, `0` disables) | `deploy/Caddyfile.example` sets `transport http { keepalive 60s }`; `deploy/site.env.example` documents the variable. |
| Fallbacks answer only GET and HEAD; other methods on an unknown URI get 404 (`Allow: GET,HEAD`) without CSRF | The starter registers no fallback. |

## Not a gap anymore, but changed in 0.2.0

| Change | What the starter did |
|---|---|
| `laravel::db::migrations!("dir")` is a module-level declaration `laravel::db::migrations!(fn migrations = "dir");` | `src/app.rs` declares `migrations()` at module level. |
| Sticky connections default to `true`; zero `Decimal` keeps scale; JSON key budget & 256 KB validation cap | Transparent; money is stored as integer minor units (`BIGINT`) and formatted by `ui::money`. |
| Upgrade guide `docs/upgrade.md` and an `upgrading-laravel-rust` agent skill ship with the framework | Our own `.cursor/skills/upgrade-laravel-rust/SKILL.md` wraps the steps with this repo's checks. |
