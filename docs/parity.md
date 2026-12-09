# Parity between the Rust and Go starters

[fastyrusty/starter](https://github.com/fastyrusty/starter) (Laravel for Rust) is the
**reference**; [fastygo/laravel-starter](https://github.com/fastygo/laravel-starter) (Laravel for
Go) repeats it. Every change lands in the Rust starter first and is mirrored in the Go starter in
the same session; this file is the same in both repositories and changes in the same commit as
the change it describes. A difference is allowed only when the language or the framework forces
it, and then it has a row below with the reason. Framework workarounds of each side live in
`docs/laravel-rust-gaps.md` (Rust) and `docs/laravel-go-gaps.md` (Go).

## What is the same

| Area | Both starters |
|---|---|
| Presets | `corporate`, `blog`, `shop`, `crm`, `kanban`; same routes, data model, demo seeds and snapshot pages |
| Admin | Filament-style panel: resources, forms, tables, runtime content types, media library, roles `admin` and `editor`, the same permission matrix (`docs/auth.md`) |
| Storage | ULID `TEXT` keys, ISO-8601 UTC `TEXT` timestamps, integer money in `*_cents`, JSON as `TEXT` (`docs/contracts.md`) |
| Schema | the framework's schema builder, never hand-written DDL; one file per migration with the same names (`database/migrations/2026_12_04_00000N_create_*`); identical tables, columns, defaults, uniques, indexes and foreign keys on SQLite and PostgreSQL (`scripts/schema-parity.py` is the same file) |
| Headless | no admin panel at build time (corporate, blog, shop; crm/kanban + headless fails to compile with a message): no `/admin` routes, views or handlers, no first-admin seed, no Admin button; `/media/{file}`, the admin tables, the public site and the managed API stay. `ADMIN_ENABLED=false` turns the panel off at run time in a full build (`/admin` 404). `HEADLESS=1` for `scripts/{export-preset,smoke,managed-smoke}.sh` and the Makefile; a headless export has `"mode": "headless"` and `"admin": null` in `buildy.template.json`; `tests/headless.rs`; CI job `headless` and the `headless` mode of `presets` |
| Admin accounts | `admin_users.password_hash` (bcrypt), no remember-me, generated first-admin password in production, `site admin:user` |
| Databases | SQLite by default; PostgreSQL opt-in with `DB_CONNECTION=postgres` + `DATABASE_URL`; every preset smoke-tested on both in CI |
| Assets | `/vendor/ui8kit/ui8kit.css?id=…` and `/vendor/ui/{theme,ui}.js?id=…`, `ASSET_URL` path prefix, Tailwind 4.3.5 standalone pinned with SHA256 (`scripts/css.sh`), ui8px 0.5.0 from commit `7e5eb9a` (`scripts/ui8px.sh`) |
| Scripts and targets | `scripts/{smoke,export-preset,css,ui8px,verify,coverage,schema-parity}`, `make help dev build release check test test-preset snapshots coverage fmt fmt-check lint verify smoke smoke-all export css css-check ui8px clean-data` |
| Export | `scripts/export-preset.sh <preset> <dir|.zip>` / `make export`, `buildy.template.json`, CI job `preset <p> alone` |
| Tests | feature tests per preset, permission matrix, route guard, schema contract, asset URLs, HTML snapshots of the same 11 pages (`make snapshots`) |
| Deploy | `deploy/` (systemd, Caddy, journald, `backup.sh` with `pg_dump`, `site.env.example`), optional `Dockerfile`, the same `deploy/README.md` sections |
| CI | jobs `verify`, `ui8kit`, `deny`, `msrv`, `coverage`, `windows`, `headless`, `presets` (full and headless), `postgres`; `release.yml` builds five targets on a `v*` tag |
| OIDC | not implemented in either: `ADMIN_AUTH=oidc` answers 501 |
| Repository | `AGENTS.md`, `.cursor/rules` and `.cursor/skills` (same recipes, plus the vendored UI8Kit contract v0.6.0 files), `skills/<name>/SKILL.md`, `docs/`, CHANGELOG, SECURITY, RELEASING, `.editorconfig` |

## Differences and why

| Topic | Rust (reference) | Go | Why |
|---|---|---|---|
| Preset selection at build time | Cargo features (`--no-default-features --features blog`) | build tags (`-tags blog`; files carry `//go:build blog \|\| !(crm \|\| kanban \|\| blog \|\| corporate \|\| shop)`) | language: Go has no features; tags are its conditional compilation |
| Headless switch | Cargo feature `headless` (`--no-default-features --features headless,blog`); `compile_error!` with crm/kanban | build tag `headless` (`-tags headless,blog`); a file with `//go:build headless && (crm \|\| kanban)` that does not compile, with the message in its error | language: features vs build tags, as for presets |
| PostgreSQL driver | optional Cargo features `laravel-rust/database-postgres,fasty-admin/postgres` | always compiled in (pure-Go pgx), chosen at run time | framework: laravel-rust gates drivers behind features; laravel/go registers driver packages in `Options.Drivers` and both are pure Go |
| Test suite on PostgreSQL | tests run on in-memory SQLite (`src/testing.rs`); PostgreSQL is covered by smoke + schema parity | also `TEST_DATABASE_URL=postgres://…` (`make postgres`, `scripts/postgres.sh`, CI `postgres` job); HTML snapshots are skipped there, they are SQLite renders (PostgreSQL sorts text by collation) | framework: `laraveltest.RefreshDatabase` can derive per-test PostgreSQL copies; the Rust test harness has no such option |
| `sessions` table | the framework's sessions migration | created by the starter's migration with the same name and a `TEXT` `user_id` | framework: laravel/go's `session.CreateTable` declares `user_id BIGINT`, which ULID ids do not fit (`docs/laravel-go-gaps.md`) |
| Auth model fields | panel's own `AdminUser` in the session | `models.AdminUser` keeps `Password` (`db:"password_hash"`) and `RememberToken` (`db:"-"`) fields | framework: the Go auth guard reads those struct fields by name; the columns stay identical |
| Migrate before serve | `boot.rs` re-runs the binary (`migrate --force`, `db:seed --force`) and re-execs with flags as env vars | `main.go` calls the commands in process (`app.Call`) and sets env vars directly | framework + language: laravel-rust has no in-process command call and setting env vars in a running multi-threaded Rust process is unsafe |
| Framework routes | `route:list` also shows laravel-rust's `/_workflow/resume`; `/healthz` is served outside the route table | `/healthz` is a registered route | framework: built-in routes of each framework; the app routes are identical (`route:list`, every preset) |
| Templates | MiniJinja (`{% %}`), `crates/ui` macros | Go `html/template`, the UI8Kit Go kit in `internal/ui8kit` | framework: each framework's view engine |
| ui8px scope | `scripts/ui8px-extract.py` lifts class literals out of the `crates/ui` macro dicts into `.ui8px/extract/`; lints that, `crates/ui8kit` (ui8px reads no class tokens in the generated MiniJinja crate) and every view | lints `resources/views` (every view; there are no app macros, components are kit primitives) | engine: ui8px cannot read classes inside MiniJinja dict literals; the generated Go kit (`internal/ui8kit`) is Go code whose recipe classes ui8px does read and flags, and the kit must not be edited (`docs/ui8kit.md`) |
| Admin builder names | `label()`, `required()`, `sortable()`, `Resource::table()` | `WithLabel()`, `Req()`, `Sort()`, `admin.NewResource()` | language: a Go struct cannot have a method and a field with the same name |
| Markdown pipeline | pulldown-cmark + ammonia | goldmark + bluemonday | language: the standard libraries of each ecosystem; same output rules (raw HTML as text, unsafe schemes removed, `rel`/`target` on links) |
| Code layout | `src/`, `crates/admin`, `crates/managed`, `crates/ui`, `crates/ui8kit` | `main.go`, `bootstrap/`, `internal/{admin,site,presets,ui8kit,boot}`, `resources/` | language: Cargo workspace crates vs Go packages |
| Tool cache | `target/tools/` | `.tools/` | language: `target/` is Cargo's output directory |
| Lint and test tools | rustfmt, clippy, nextest, llvm-cov, cargo-deny + machete, MSRV from `rust-version` | gofmt, vet, staticcheck, `go test` (race in coverage), govulncheck + `go mod tidy -diff`, minimum Go from the `go` directive | language |
| Snapshot files | insta `tests/snapshots/*.snap`, `INSTA_UPDATE=always` | golden `tests/snapshots/*.html`, `UPDATE_SNAPSHOTS=1` | language: insta is Rust-only; same pages and redactions |
| Docker build stage | `rust:1.100.1-bookworm`, `strip` | `golang:1.27-bookworm`, `CGO_ENABLED=0 -ldflags "-s -w"` | language |
| Version source | `Cargo.toml` `version` | `internal/version/version.go` | language: Go modules carry no package version |
| Windows smoke wait | 30 s | 120 s | the first start of a new Go binary on the Windows runner is held by Defender scanning |
| Starter name in data | `FR-` order numbers, "FastyRusty", Rust tag and code sample in the blog seed | `FG-`, "FastyGo", Go tag and code sample | name of each starter, nothing else differs in the seeds |
| BuildY managed-mode add-on | `crates/managed`: read-only `/api/v1` contract API (manifest, entries, terms, taxonomies, comments, menus, settings, dictionary, openapi) and API tokens (`managed:token-create\|list\|revoke`, `GET\|POST /api/v1/tokens`, `DELETE /api/v1/tokens/{id}`), writes with versions and revisions (entries, terms, comments, menu, settings and one settings key; strict mode), runtime content types (`/api/v1/content-types`, scopes `types:read\|write`) and their records as entries, revision restore, media upload and delete, the site graph, `POST /mcp` (28 tools of the shared contract buildytech/mcp, pinned by tag), only with `BUILDY_MANAGED=1` and PostgreSQL; `scripts/managed-smoke.sh` in CI `postgres` | `internal/managed`: the same read API, the same API tokens with `GET\|POST /api/v1/tokens` and `DELETE /api/v1/tokens/{id}`, the same writes, content types, restore, media upload and delete, site graph and `/mcp` | Rust is the reference: every managed change lands in the Rust starter first and is mirrored in the Go starter in the same session, and this file is updated in the same commit. Token create/revoke over REST is in both. Two things exist only in Go so far and are listed in the **Pending in Rust** row: revisions for saves made in the site's own `/admin`, and the content of `get_dictionary` |
| CSRF failure status | `403` with `X-CSRF-Error: token-mismatch` (laravel-rust 0.3.0); `tests/route_guard.rs` and `tests/presets.rs` assert both | `419` without that header (laravel/go 0.2.0); `tests/feature/corporate_test.go` asserts 419 | framework: laravel-rust 0.3.0 dropped the non-standard 419; laravel/go 0.2.0 still returns 419 (verified with a cross-site `POST /admin/login` on both) |
| Server idle timeout | 75 s by default, `SERVER_IDLE_TIMEOUT` in seconds (`0` disables), documented in `deploy/site.env.example` | fixed 2 minutes in laravel/go 0.2.0 (`serve.go`), no env var | framework. The shared `deploy/Caddyfile.example` sets Caddy's upstream `transport http { keepalive 60s }`, below both |
| Unknown URI with a non-GET/HEAD method | `404` with `Allow: GET,HEAD`; fallbacks never run for other methods, so no CSRF 403 (laravel-rust 0.3.0) | `404` without `Allow` | framework. Neither starter registers a fallback; both answer 404 (verified with `POST /definitely-missing`) |
| **Pending in Rust** | app screens keep their own HTML with token classes; texts are written in the templates (`crates/ui/src/text.rs` covers only kit macros); kit `ui8kit_minijinja` 3.6.1; managed mode: saves made in the site's own `/admin` write no revision, and `get_dictionary` answers an empty `messages` | every app screen is drawn with kit primitives, every text comes from the `DictionaryV04` dictionary `resources/lang/en.json` (checked by `internal/text` tests); `ui.js` reads its strings from data attributes; Go kit 3.7.1; managed mode: admin saves write a revision through the `admin.Revise` hook (author `admin`), and `get_dictionary` answers the `resources/lang` strings | not a necessity: the Go starter did this before the Rust-first rule. The screens need a rewrite of every MiniJinja screen; the dictionary content follows from that. Admin-save revisions need a hook in `crates/admin` for every panel write (create, update, delete). These are the items left to port to Rust |

Update this file in the same commit as any change to either starter.
