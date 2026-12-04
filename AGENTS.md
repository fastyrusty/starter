# AGENTS.md — FastyRusty starter

Read this whole file before you change anything. It is self-contained: every rule and command
you need is here. `.cursor/rules/` and `.cursor/skills/` repeat parts of it in more detail.

## What this is

A website as **one Rust binary** (`site`): [Laravel Rust](https://laravel.com/rust) 0.2.0
(Axum/Tokio) + SQLite + MiniJinja templates + a Filament-style admin panel. Templates and
CSS/JS are embedded in the binary. Five presets share the code; `APP_PRESET` picks one:

| Preset | Public site | Admin resources |
|---|---|---|
| `corporate` | `/`, `/services`, `/cases`, `/team`, `/p/{slug}`, `/contact` (stores leads) | pages, services, cases, team, leads |
| `blog` | `/`, `/posts/{slug}` (+ comments), `/categories`, `/tags/{slug}` | posts, categories, tags, comments |
| `shop` | `/` catalog, `/products/{slug}`, `/cart`, `/checkout`, `/orders/{number}` | products, categories, orders, order items |
| `crm` | `/` landing, `/app` deals pipeline (login, drag and drop) | companies, contacts, deals |
| `kanban` | `/` landing, `/app` boards, `/app/boards/{slug}` (drag and drop) | boards, columns, tasks |

Every preset also has: `/admin` (panel), `/admin/types` (runtime content types),
`/admin/media` (uploads), `/c/{type}` + `/c/{type}/{id}` (published content-type records),
`/media/{file}`, `/healthz`.

## Commands

```sh
make verify                    # REQUIRED before you finish: fmt --check + clippy -D warnings + tests + build
make dev PRESET=blog PORT=8000 # dev server on 127.0.0.1:8000; GET /healthz = 200 when ready
make test                      # cargo test --locked --workspace
make smoke PRESET=shop         # curl end-to-end check (starts the binary on a temp data dir)
make release                   # target/release/site, single binary
scripts/verify.sh              # same as make verify, without make
```

`cargo run -- dev --preset blog --port 4000` is the preview contract: binds `127.0.0.1`, port
from `--port` or `PORT`, migrates and seeds automatically, ready when `GET /healthz` returns 200.
Admin login on a fresh database: `admin@example.com` / `password` (`ADMIN_EMAIL`,
`ADMIN_PASSWORD`) in `dev`/local only. With `APP_ENV=production` (also the default of a plain
`site serve`) the password `password` never signs in, and `db:seed` gives the first admin a
random password in `$APP_DATA_DIR/initial-admin-password` (0600) unless `ADMIN_PASSWORD` is
12+ characters. Other commands: `site migrate`, `site db:seed`, `site admin:user <email>
[--role admin|editor]` (password asked in a terminal or read from stdin, never argv),
`site --help`.

Builds must work offline after `cargo fetch --locked`: never add git dependencies, keep
`Cargo.lock` committed, prefer crates without C dependencies (SQLite is bundled by sqlx).
The toolchain is pinned in `rust-toolchain.toml`. On small machines use `JOBS=4 make verify`.

## Layout

```
src/main.rs            binary entry; flags → env (boot.rs), then Laravel's CLI
src/boot.rs            --preset/--port/--host/--data-dir, data dir, APP_KEY file, auto migrate+seed
src/app.rs             providers (ui, admin), views namespace `site`, routes, /healthz
src/config.rs          StarterConfig (APP_PRESET, SITE_NAME, ADMIN_EMAIL, ...)
src/presets/mod.rs     Preset enum, panel(), routes(), seed() dispatch, Settings resource
src/presets/<p>.rs     one preset: typed inputs, admin resources, public handlers, seed data
src/presets/shop/checkout.rs  the shop's order rules (cart items, stock check, total, place_order)
src/presets/board.rs   shared drag-and-drop board types (crm, kanban)
src/site.rs            render() with layout data, /c/{type} content pages
src/data.rs            JSON row helpers: insert, find_by, text, int, move_to (+ pure reorder)
database/sql/*.sql     portable schema (SQLite + PostgreSQL), one file per preset
database/migrations/   one .rs per SQL file (run_sql); add new files, never edit shipped ones
database/seeders/      db:seed: first admin + preset demo data (idempotent)
resources/views/       site templates (`site::<dir>.<name>`), MiniJinja
crates/ui/             UI kit: views/components.html (macros), icons.html, public/ui.css, ui.js;
                       src/lib.rs: markdown() (pulldown-cmark + ammonia), money(), asset URLs
crates/admin/          admin panel: schema.rs (Field/Column/Table), resource.rs, http.rs, views/
                       (POST /admin/markdown/preview renders the editor's Preview tab)
tests/presets.rs       feature tests per preset (#[laravel::test])
tests/assets.rs        UI asset URLs are root-relative; ASSET_URL prefix
scripts/smoke.sh       curl smoke test; scripts/export-preset.sh single-preset export
docs/                  per-preset docs, admin, contracts, auth, Laravel Rust gaps
deploy/                systemd unit, Caddyfile, env example, deploy README
```

## Hard rules

1. **Verify.** Run `make verify` and make it pass before you say you are done. Nothing runs it
   for you. If you changed pages or forms, also run `make smoke PRESET=<preset>`.
2. **Schema changes** only through a new pair: `database/sql/<name>.sql` + a migration file
   `database/migrations/YYYY_MM_DD_HHMMSS_<name>.rs` calling `admin::migrate::run_sql`.
   Never edit a shipped migration (the migrations directory is mounted once with
   `laravel::db::migrations!(fn migrations = "database/migrations");` at module level in
   `src/app.rs`; the 0.1 expression form `migrations!("dir")` no longer compiles). SQL must be portable (SQLite + PostgreSQL): `TEXT` ids
   (ULID, generated in Rust), `TEXT` ISO-8601 UTC timestamps (`2026-12-04T10:30:00Z`),
   `BIGINT` integers, money as `BIGINT` minor units (`*_cents`), booleans as `BIGINT` 0/1,
   JSON as `TEXT`. No `AUTOINCREMENT`, no SQLite-only functions, statements end with `;\n`.
   Every table has `id TEXT PRIMARY KEY`, `created_at`, `updated_at`.
3. **Saves go through typed input.** Every admin resource that users edit has a
   `#[laravel::input] #[validate(anyone)] #[derive(Serialize)]` struct registered with
   `.input::<T>()`; public forms call `request.validate::<T>().await?`. Field names in the
   struct must match `Field` names. Authorization is the panel's policies (`ResourcePolicy`,
   `PanelPolicy` in `crates/admin/src/auth.rs`), not the input struct.
4. **Templates** are MiniJinja, embedded with `laravel::embed!`. Names use dots:
   `site::blog.show` → `resources/views/blog/show.html`. Undefined variables are errors:
   use `x is defined` / `x|default(...)`. Never name view data `attributes` (it hides a helper).
   Every POST form has `{{ csrf_field() }}`; JS sends the `X-CSRF-TOKEN` header from the
   `csrf-token` meta tag.
5. **UI kit only.** Build pages from `crates/ui/views/components.html` macros
   (`{% import "ui::components" as ui %}`), icons from `ui::icons`, and existing classes in
   `crates/ui/public/ui.css`. No inline `style=`, no CDN, no external fonts or scripts, no
   frameworks. Spacing is an **8px scale** (`gap-2`=8px, `gap-4`=16px, `p-6`=24px, ...);
   4px (`--s-h`) is allowed only inside controls. Add CSS to `ui.css` only when no class fits.
   Accessibility: every page has a skip link to `#main`; link help and error text to the
   control with `describedby` (`ui.field_error(name, id=...)` renders `<id>-error`); interactive
   widgets work from the keyboard (kanban cards have move buttons and Alt+arrow keys).
   Link CSS and JS with `ui_asset('ui.css')` / `asset_path('ui', file)` (root-relative
   `/vendor/ui/…?id=…`). Do not use `vendor_asset()`: it returns an absolute URL with the
   request host, which breaks behind a preview proxy. If the app is served under a path
   prefix, set `ASSET_URL` to that prefix with no trailing slash (for example `/p/abc`).
6. **Single binary.** Assets live in `crates/ui/public/` and templates in `*/views/`; both are
   committed source and embedded at compile time. Never generate files into `dist/` or
   depend on files next to the binary.
7. **Security.** Admin pages sit behind `RequireAdmin`; app pages outside `/admin` use
   `presets::require_admin()`. Public POST routes get `Throttle::per_minute(n).bucket(..)`.
   Production (`APP_ENV=production`) answers only the host in `APP_URL`. Never log or commit
   secrets; `.env` is git-ignored; set a strong `ADMIN_PASSWORD` for anything public. Never
   pass passwords on the command line. `TRUSTED_PROXIES` is loopback or the real proxy IP,
   never `*`. Markdown is rendered only through `|markdown` / `ui::markdown` (sanitized by
   ammonia); never mark user HTML `|safe`. Multi-row writes that must stay consistent
   (checkout, reordering) run in `db::transaction`.
8. **Git and files.** Do not add `.cursor/hooks.json`, `.cursor/sandbox.json` or
   `.cursor/mcp.json`. Do not commit `target/`, `.env` or `storage/app/*`.
9. **Keep presets independent.** Each preset compiles alone (`cargo build --no-default-features
   --features blog`); code shared by two presets goes in `src/presets/board.rs`, `src/data.rs`
   or the crates.

## Recipes (details in `.cursor/skills/`)

- **Add an admin resource:** table SQL + migration, typed input struct, then in the preset's
  `panel()`: `Resource::table("name").icon(..).group(..).input::<T>().form(Form::new().fields([...])).columns(Table::new().column(...))`.
  Field kinds: text, email, url, textarea, markdown, number, money, select, relation,
  relation_many, boolean, date, datetime, image, file, slug, json, color.
- **Add a public page:** handler in the preset module returning
  `render(&session, "site::<dir>.<name>", "/active-path", json!({...}))`, a route in its
  `routes()`, a template extending `site::layout` with `{% block content %}`, a test in
  `tests/presets.rs`.
- **Add a content type without code:** `/admin/types` → name, slug, fields. Records appear
  under "Content types" in the panel and publicly at `/c/<slug>` when `status = published`.
- **Add a field type:** `FieldType` in `crates/admin/src/schema.rs`, validation/normalisation
  in `values.rs` (`check`), input markup in `crates/admin/views/resources/field.html`, a unit test.
- **Add a UI component:** a macro in `crates/ui/views/components.html`, classes in `ui.css`
  following the 8px scale, used from a template.
- **Markdown fields** (`Field::markdown`) render `ui.markdown_editor`: a mono textarea plus
  a toolbar (bold, italic, heading, link, list, code; Ctrl+B/I/K) and Write/Preview tabs from
  `ui.js`. Preview POSTs `{markdown}` as JSON with `X-CSRF-TOKEN` to `/admin/markdown/preview`
  (admin login required) and shows the server's sanitized HTML. Without JS it is a plain
  textarea. Use the macro outside the panel only with a preview route behind auth.

## Done means

`make verify` passes, new behaviour has a test (unit test in the crate or a feature test in
`tests/presets.rs`), the docs in `docs/` match what you changed, and you can name the command
you ran to check it.
- **Upgrade Laravel Rust:** bump the version in the root `Cargo.toml`, read the framework's
  `docs/upgrade.md`, fix the code, re-check `docs/laravel-rust-gaps.md` (skill `upgrade-laravel-rust`).
