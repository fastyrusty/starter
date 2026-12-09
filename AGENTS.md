# AGENTS.md — FastyRusty starter

Read this whole file before you change anything. It is self-contained: every rule and command
you need is here. `.cursor/rules/` and `.cursor/skills/` repeat parts of it in more detail.
They also carry the UI8Kit contract v0.6.0 rules `00-ui8kit-core`…`05-checks-baselines` and the
`ui8kit-*` skills, vendored unchanged (provenance in `.cursor/UI8KIT-CONTRACT.md`; starter
deviations in `docs/ui8kit.md`).

## What this is

A website as **one Rust binary** (`site`): [Laravel Rust](https://laravel.com/rust) 0.3.0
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

**Headless** (Cargo feature `headless`, corporate/blog/shop only): no `/admin` routes, views or
handlers; the public site, `/media/{file}`, the managed API and the tables stay. Build with
`cargo build --no-default-features --features headless,blog` or `make build HEADLESS=1
PRESET=blog`; export with `HEADLESS=1 scripts/export-preset.sh blog <out>`. A full build turns the
panel off at run time with `ADMIN_ENABLED=false`. Panel-only code carries
`#[cfg(not(feature = "headless"))]`; details in `docs/admin.md` ("Without the panel").

## Rust is the reference

This starter is the reference for its Go twin [fastygo/laravel-starter](https://github.com/fastygo/laravel-starter).
Every change lands here first and is mirrored in the Go starter in the same session, with the same
names (paths, scripts, Makefile targets, env vars, docs, CI job names, snapshot pages, commit
messages). `docs/parity.md` is identical in both repositories and is updated in the same commit
as the change. A difference is allowed only when the language or the framework forces it, and
then it gets a row with the reason in `docs/parity.md`. Never develop a feature in one starter alone.

## Commands

```sh
make check PRESET=shop         # fast loop while editing: type-check one preset (about a second)
make test-preset PRESET=shop   # that preset's tests only
make verify                    # REQUIRED before you finish: fmt --check + clippy -D warnings + tests + build
make snapshots                 # re-record HTML snapshots after an intended change, then read the diff
make coverage                  # line coverage with floors (cargo-llvm-cov), as CI runs it
make dev PRESET=blog PORT=8000 # dev server on 127.0.0.1:8000; GET /healthz = 200 when ready
make test                      # cargo test --locked --workspace (minus the generated ui8kit crate)
make smoke PRESET=shop         # curl end-to-end check (starts the binary on a temp data dir)
make clippy test HEADLESS=1 PRESET=blog  # the headless build (no admin panel) of one preset
make release                   # target/release/site, single binary
make css                       # rebuild crates/ui/assets/ui8kit.css after class changes (CI checks it)
make ui8px                     # ui8px 0.5.0 lint of the kit layer and every view, must be 0 violations (needs node)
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
`Cargo.lock` committed, prefer crates without C dependencies (SQLite is bundled by laravel-rust through rusqlite since 0.3.0).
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
database/migrations/   schema builder migrations (one .rs per preset + site); add new files, never edit shipped ones
crates/admin/src/migrate.rs   `id(table)` / `timestamps(table)` column conventions for migrations
database/seeders/      db:seed: first admin + preset demo data (idempotent)
resources/views/       site templates (`site::<dir>.<name>`), MiniJinja
crates/ui/             UI kit on UI8Kit: views/components.html (ui.* macros), icons.html (Lucide),
                       styles/*.css -> assets/ui8kit.css (Tailwind v4, `make css`), public/ui.js,
                       theme.js; src/lib.rs: markdown(), money(), asset URLs; src/text.rs: ui_text
crates/ui8kit/         GENERATED by `npx ui8kit@3.6.1 add` (ui8kit_minijinja): never edit by hand
resources/ui8kit/      /ui8kit showcase page (registry blocks as JSON, src/ui8kit.rs)
.ui8px/policy/         ui8px class policy (preset ui8kit + a few allowed tokens); `make ui8px`
crates/admin/          admin panel: schema.rs (Field/Column/Table), resource.rs, http.rs, views/
                       (POST /admin/markdown/preview renders the editor's Preview tab)
crates/managed/        BuildY managed-mode add-on: /api/v1 contract API + API tokens, registered only
                       with BUILDY_MANAGED=1 on PostgreSQL (docs/managed.md, scripts/managed-smoke.sh)
tests/presets.rs       feature tests per preset (#[laravel::test])
tests/route_guard.rs   walks the route table: RequireAdmin, CSRF (403 + `X-CSRF-Error: token-mismatch`), Throttle on public writes
tests/permissions.rs   role × action matrix over HTTP (the spec of the policies)
tests/snapshots.rs     insta HTML snapshots of key pages (tests/snapshots/*.snap)
tests/assets.rs        UI asset URLs are root-relative; ASSET_URL prefix
scripts/smoke.sh       curl smoke test; scripts/export-preset.sh single-preset export
docs/                  architecture (request flow map), per-preset docs, admin, contracts, auth, gaps
deploy/                systemd unit, Caddyfile, env example, deploy README
```

## Hard rules

1. **Verify.** Run `make verify` and make it pass before you say you are done. Nothing runs it
   for you. If you changed pages or forms, also run `make smoke PRESET=<preset>`.
2. **Schema changes** only through a new migration file
   `database/migrations/YYYY_MM_DD_HHMMSS_<name>.rs` written with the Laravel Rust schema builder
   (`tx.schema().create("t", |table| { admin::migrate::id(table); ...; admin::migrate::timestamps(table); })`
   or `.alter("t", ..)`); no raw SQL, no `.sql` files. Never edit a shipped migration (the
   migrations directory is mounted once with
   `laravel::db::migrations!(fn migrations = "database/migrations");` at module level in
   `src/app.rs`; the 0.1 expression form `migrations!("dir")` no longer compiles). The schema must
   stay identical on SQLite and PostgreSQL: `text("id").primary()` ULID keys, `text` ISO-8601 UTC
   timestamps (`2026-12-04T10:30:00Z`), `big_integer` integers, money as minor units (`*_cents`),
   booleans as `big_integer` 0/1, JSON as `text`. Do not use `ulid()`, `timestamps()`, `id()`,
   `string()` or `foreign_ulid()`: they change the column types the queries rely on. Foreign keys:
   `text("x_id")` then `table.foreign(["x_id"]).references("t", ["id"]).cascade_on_delete()` (or
   `.null_on_delete()`). Every table has `id`, `created_at`, `updated_at`. Keep the Go twin
   `fastygo/laravel-starter` in step (`docs/parity.md`).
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
   (`{% import "ui::components" as ui %}`), which are built on UI8Kit primitives
   (`{% import "ui8kit.html" as kit %}`, `compose/*.html` parts), icons from `ui::icons`
   (Lucide names), and Tailwind token utilities (`bg-card`, `text-muted-foreground`, ...).
   No inline `style=`, no CDN, no external fonts or scripts, no frameworks. Spacing is an
   **8+4 scale** on blocks and layouts (`gap-2`=8px, `gap-4`=16px, `p-6`=24px, 4px steps
   only inside controls); app screens and the admin may deviate. Never edit `crates/ui8kit/**`
   (regenerate with `npx ui8kit@3.6.1 add`). After changing classes in views run `make css`
   (CI fails on a stale `crates/ui/assets/ui8kit.css`) and `make ui8px` (0 violations).
   Brand only by overriding shadcn variables in `crates/ui/styles/brand.css`. User values
   never go into a primitive's `children` unescaped: `{% set x %}{{ value }}{% endset %}`.
   Accessibility: every page has a skip link to `#main`; link help and error text to the
   control with `describedby` (`ui.field_error(name, id=...)` renders `<id>-error`); interactive
   widgets work from the keyboard (kanban cards have move buttons and Alt+arrow keys).
   Link CSS and JS with `asset_path('ui8kit', 'ui8kit.css')` / `ui_asset('ui.js')`
   (root-relative `/vendor/…?id=…`). Do not use `vendor_asset()`: it returns an absolute URL with the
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
10. **Lints are the style guide.** `Cargo.toml` `[workspace.lints]` + `clippy -D warnings`:
    no `unwrap()`/`expect()` outside tests, no needless clones or by-value parameters,
    `Arc::clone(&x)`, no `dbg!`/`todo!`, no `unsafe` (only `src/boot.rs` sets env vars, with
    `#[expect(unsafe_code)]`). Public items of `crates/admin` and `crates/ui` need doc
    comments (`missing_docs`). Do and don't examples: `.cursor/rules/40-rust-ownership.mdc`.
11. **Keep it Laravel-simple.** Handler (controller) → `#[laravel::input]` (request) →
    policy → `db::table` (model). No wrappers around Laravel Rust APIs, no DI containers,
    no inheritance-style traits, no DDD layers; the one rules module is
    `src/presets/shop/checkout.rs`. Extract shared code on the third repeat. Framework
    workarounds live in one place each and are listed in `docs/laravel-rust-gaps.md`.

## Review checklist (the compiler does not check these)

Answer each for every change before you finish; say in the commit message what you checked.

- **Who can call it?** New route under `/admin` or `/app` → behind `RequireAdmin`; public
  write → `Throttle`; every form has `csrf_field()`. `tests/route_guard.rs` fails otherwise.
- **Who may do it?** Policy decides, not the handler or the template. Changed a policy →
  change `MATRIX` in `tests/permissions.rs` and the table in `docs/auth.md`.
- **What if it runs twice, or two at once?** Double submit, two tabs, two buyers: multi-row
  writes in `db::transaction`, guarded updates (`stock >= n`), idempotent seeders.
- **What does the user see?** HTML changed → `make snapshots` diff read and intended;
  errors are messages, not 500s; no user HTML through `|safe`.
- **Does every preset still build alone?** `cargo build --no-default-features --features <p>`.
- **What breaks on upgrade?** No new framework workaround without a line in
  `docs/laravel-rust-gaps.md`; no edits to shipped migrations; migrations only add.
- **Is there a test for the new behaviour,** and does the commit message say what changed and why?

## Recipes (details in `.cursor/skills/`)

- **Add an admin resource:** schema-builder migration, typed input struct, then in the preset's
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
- **Add a UI component:** a macro in `crates/ui/views/components.html` built from `kit.*`
  primitives and `compose/*` parts (no bare HTML, no user input in `children`, texts from
  `ui_text` in `crates/ui/src/text.rs`), token classes on the 8+4 scale, a case in
  `crates/ui/src/render_tests.rs`, then `make css` and `make ui8px`.
- **Markdown fields** (`Field::markdown`) render `ui.markdown_editor`: a mono textarea plus
  a toolbar (bold, italic, heading, link, list, code; Ctrl+B/I/K) and Write/Preview tabs from
  `ui.js`. Preview POSTs `{markdown}` as JSON with `X-CSRF-TOKEN` to `/admin/markdown/preview`
  (admin login required) and shows the server's sanitized HTML. Without JS it is a plain
  textarea. Use the macro outside the panel only with a preview route behind auth.

## Done means

`make verify` passes, new behaviour has a test (unit test in the crate or a feature test in
`tests/presets.rs`; business rules and permissions get the test first), the review checklist
above is answered, snapshots are updated only for intended changes, the docs in `docs/` match
what you changed, and you can name the command you ran to check it. Add a line for every user-visible change
under `## [Unreleased]` in `CHANGELOG.md`; releases follow `docs/RELEASING.md`.
- **Upgrade Laravel Rust:** bump the version in the root `Cargo.toml`, read the framework's
  `docs/upgrade.md`, fix the code, re-check `docs/laravel-rust-gaps.md` (skill `upgrade-laravel-rust`).
