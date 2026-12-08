# Laravel Rust 0.3.0: gaps and workarounds

Things the starter works around. Re-check them when upgrading `laravel-rust`.

Last re-check: upgrade 0.2.0 → **0.3.0** (2026-12-09). 0.3.0 changes CSRF failures (403 instead of 419), replaces
`sqlx` and the `Any*` database types with one driver layer, closes a session-fixation hole, adds a 75 s server idle
timeout, limits fallbacks to GET/HEAD and puts CSP nonces on its error pages (`docs/upgrade.md` of `laravel/rust-framework`
at `v0.3.0`). None of the gaps below is closed by it; the error-page CSP nonce is **partial**, and the driverless-package
gap still fails to compile, now inside the new driver layer. The *Status in 0.3.0* column records how each one was checked.

| Gap | Workaround here | Status in 0.3.0 |
|---|---|---|
| App views (`resources/views`) and `public/` are read from disk by default | Templates and CSS/JS are embedded with `laravel::embed!`: view namespaces (`site::`, `admin::`, `ui::`) and `routing().assets("ui", ..)` served at `/vendor/ui/...` | still present (embed docs unchanged) |
| The CLI has no hook to run migrations before `serve` | `boot.rs` re-runs the binary with `migrate --force` and `db:seed --force` before serving (`AUTO_MIGRATE=false` to skip; `deploy/site.service` does that and runs `site migrate --force` as an explicit `ExecStartPre` release step) | still present (no serve-time migrate option in 0.2.0) |
| `Application::run()` parses `std::env::args` itself, so custom flags would be rejected | `boot.rs` turns `--preset/--port/--host/--data-dir` and `dev` into environment variables, then `exec`s itself with the remaining Laravel arguments (Unix; a child process on Windows) | still present (`src/foundation/console.rs` unchanged) |
| No default data directory or generated `APP_KEY` for a downloaded binary | `boot.rs` picks a per-OS data dir, derives `DATABASE_URL`, and stores a random key in `$APP_DATA_DIR/app.key` | still present |
| The builder's typed columns (`ulid`, `timestamp`, `id`, `string`) do not match the starter's storage contract (ULID `TEXT` keys, ISO-8601 `TEXT` timestamps) | Migrations use `text(..)`, `big_integer(..)` and explicit foreign keys; `admin::migrate::{id, timestamps}` hold the two conventions (`docs/contracts.md`). The old `run_sql` helper is gone: the schema builder (`tx.schema()`) generates the DDL for SQLite and PostgreSQL, and no migration uses raw SQL | resolved in 0.2.0 by moving to the builder (it needs no workaround); `foreign_ulid` has no `text` variant, hence `table.foreign([..]).references(..)` |
| The model layer expects integer ids and its own auth guard | Generic `db::table` builder + a JSON `Row` (`FromRow`) with ULID text ids; the panel has its own session-based `AdminUser` with `Authorizable` policies | still present |
| A package built without a database driver feature does not compile (the driver enums are empty) | `fasty-admin` has a default `sqlite` feature (`postgres` optional) | still present, **re-tested on 0.3.0**: `cargo check -p fasty-admin --no-default-features` fails with 36 errors in `laravel-rust-database` (non-exhaustive matches on the empty `DriverRow`, `DriverConn`, `DriverOptions`). `AnyTransaction` is gone, but its replacement `Transaction` wraps the same per-driver enums |
| `laravel::config()` returns a temporary; `section()` borrows it | Bind it first: `let config = laravel::config(); let s = config.section::<T>();` | still present |
| View names must use dots (`site::blog.show`), not slashes | Documented in `AGENTS.md` and rules | still present |
| A view data key named `attributes` hides the `attributes()` helper and fails rendering | Renamed (`specs`) and documented | still present |
| MiniJinja imports are per template | Every template and include imports `ui::components` itself | still present |
| Production rejects hosts other than `APP_URL` with 400 | `boot.rs` sets `APP_URL=http://localhost:<port>` when unset; deploy docs say to set it | still present, **re-tested on 0.3.0** (`APP_ENV=production`): `Host: evil.test` → 400, `Host: example.com` → 200, `/healthz` → 200 for any host |
| Content-type records cannot be filtered in SQL without JSON functions | Filtering/sorting of runtime content types happens in Rust (fine for thousands of records); use a real table for more | still present |
| No built-in image processing | Media are stored as uploaded | still present |
| Framework error pages (404, 500) carry inline `<style>` | `deploy/Caddyfile.example` allows `style-src 'unsafe-inline'`; own pages use only the embedded CSS | **partial in 0.3.0**: the error pages put `nonce="…"` on their inline `<style>`/`<script>` only when the request registered a nonce with `view::use_csp_nonce` (middleware that also sends the matching CSP header). The starter sets no nonce and its CSP is a static Caddy header, so **re-tested on 0.3.0**: a 404 still has `<style>` without a nonce. Closing it means moving the CSP header into app middleware that generates a per-request nonce |
| The `web` group starts a session (cookie) on every public page | Accepted; documented in `deploy/README.md` | still present |
| `vendor_asset()` returns an absolute URL with the request host (`http://<host>/vendor/…?id=…`) | Templates use `ui_asset()` / `asset_path()`, which keep only path and query and prepend `ASSET_URL` when set | still present in 0.3.0 (`url::vendor_asset` uses `context.origin()`; `Assets::hash` is `pub(crate)`; no path-only API). Workaround added. |
| `APP_ENV` defaults to `production` when unset | A plain `site serve` (double-clicked binary, Docker, systemd) is production. `db:seed` never uses the default admin password there (random one in `$APP_DATA_DIR/initial-admin-password`, 0600); the login refuses `password`; `site dev` sets `APP_ENV=local` | framework default (`config/app.rs`); found in the December 2026 update |
| No HTML sanitizer for user Markdown | `ui::markdown` = pulldown-cmark (raw HTML → text) + `ammonia` (safe tags, `http/https/mailto/tel` only, `rel="nofollow noopener noreferrer"`, `target="_blank"` on absolute links) | not provided by the framework |
| `console.password()` needs a terminal; there is no "read a secret from stdin" for scripts | `admin:user` prompts when interactive, otherwise reads the first stdin line; passwords are never arguments | still present |
| The test app's `refresh_database()` refuses to run unless `APP_ENV=testing` | Production-only behaviour (default password refused, seeding rules) is unit-tested as pure functions (`admin::auth::default_password_refused`, `strong_enough`) instead of feature tests | still present |
| `db::table` has no row locking (`SELECT … FOR UPDATE`) | Checkout runs in `db::transaction` and decrements with `stock = stock - n WHERE stock >= n` (`decrement` + filter), checking the affected-row count | still present |
| The route table lists middleware as type-name strings (`RouteInfo.middleware`), not values | `tests/route_guard.rs` matches name suffixes (`::RequireAdmin`, `::PreventRequestForgery`, `::Throttle`); a rename in the framework fails that test loudly rather than silently passing | found in the December 2026 checklist |
| The framework registers `/_workflow/resume` (GET/POST) with no web middleware | Allow-listed in `tests/route_guard.rs` as a framework route (signed workflow URLs; the starter defines no workflows) | found in the December 2026 checklist |
| `std::env::set_var` is `unsafe` in edition 2024 | The only `unsafe` in the starter, in `boot.rs` before any thread starts, `#[expect(unsafe_code)]`; workspace `unsafe_code = "deny"`, the crates `forbid` | language rule, not the framework |

## Not a gap anymore, but changed in 0.2.0

| Change | What the starter did |
|---|---|
| `laravel::db::migrations!("dir")` is now a module-level declaration `laravel::db::migrations!(fn migrations = "dir");` | `src/app.rs` and `crates/admin/src/panel.rs` declare `migrations()` at module level (rust-analyzer can index the migration files). Agents must use the new form. |
| Sticky connections default to `true` | No effect: the starter uses one connection without read replicas. |
| Zero `Decimal` keeps its scale (`0.00`) | No effect: money is stored as integer minor units (`BIGINT`) and formatted by `ui::money`. |
| JSON key budget (10× `LimitBody`) and 256 KB cap on validation errors; faster typed input decoding | Transparent; all typed `#[laravel::input]` forms and tests pass unchanged. |
| SQLite `REAL` decimals decoded without float noise | Not used. |
| `jobs` queue index is now `(queue, id)` | The starter has no database queue. |
| Upgrade guide `docs/upgrade.md` and an `upgrading-laravel-rust` agent skill ship with the framework | Our own `.cursor/skills/upgrade-laravel-rust/SKILL.md` wraps the steps with this repo's checks. |

## Changed in 0.3.0 (not gaps, but visible to starter users)

| Change | What the starter did |
|---|---|
| CSRF token mismatches return `403` with `X-CSRF-Error: token-mismatch` instead of `419` | Tests assert 403 and the header (`tests/route_guard.rs`, `tests/presets.rs`); docs updated. The Go twin still gets 419 from laravel/go 0.2.0 (`docs/parity.md`). |
| `AnyTransaction` → `Transaction`, `AnyRow` → `Row`, `sqlx` removed | The 10 migration files take `&mut Transaction<'_>`; `crates/admin/src/store.rs` imports `Row as DbRow` (it has its own `Row`). |
| Session fixation: a store-backed session no longer adopts an ID from the cookie that is not in the store | Nothing to change: the admin login already calls `session.regenerate()`. |
| The server closes idle connections after 75 s (`SERVER_IDLE_TIMEOUT`, `0` disables) | `deploy/Caddyfile.example` sets `transport http { keepalive 60s }`; `deploy/site.env.example` documents the variable. |
| Fallbacks answer only GET and HEAD; other methods on an unknown URI get 404 (`Allow: GET,HEAD`) without CSRF | Nothing to change: the starter registers no fallback. |
| JSON `404`/`405` for unknown API URIs | Only for framework API routes; the managed add-on registers its own `/api/v1` routes and is covered by its tests and smoke. |
