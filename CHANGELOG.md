# Changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). While the version is `0.x`,
any release may contain breaking changes.

> Pre-release software: the starter evolves together with Laravel Rust, which is not released yet.

## [Unreleased]

### Added

- Managed mode, `/mcp`: the nine tools of buildytech/mcp contract 0.3.0 for routes the API already served: `list_content_types`, `get_content_type` (`types:read`), `create_content_type`, `update_content_type`, `delete_content_type` (`types:write`), `restore_revision` (`entries:write`), `delete_media` (`media:write`), `get_setting` (`settings:read`), `set_setting` (`settings:write`); 37 tools. `buildy-mcp` is pinned by commit (`rev = "1ffefbd…"`, the contract is not tagged yet); the CI conformance job checks out the pinned tag or commit. Contract re-vendored at ui8kit/contract `da743d4` (`mcp-tools.json` lists the 37 tools, `proposed` only the scopes `orders:read`, `users:read`); `/api/v1/mcp-tools.json` lists only the tools `/mcp` serves.
- Managed mode, `commerce` cargo feature (off by default; `cargo build --features commerce`, also with `headless`): the ui8kit/contract commerce records in `commerce_orders`, `commerce_order_lines`, `commerce_payments`, `commerce_refunds`, `commerce_entitlements` (migration in `crates/managed/database/commerce`, integer `*_minor` money, one currency per record) and the read-only `GET /api/v1/orders` (newest first with lines; filters `status`, `customer_email`, `q`; paging) and `GET /api/v1/orders/{id}` (id or number), scope `orders:read`, which exists only in such a build. Its `openapi.json` keeps the order routes; a default build has no commerce tables, routes or scope. CI job `commerce`: clippy and tests with the feature, then the contract check of the full and the headless commerce build on PostgreSQL with `EXTRA_SCOPES=orders:read`, which loads `scripts/contract-commerce.sql` (one paid order with lines, payment, refund and entitlement).

- Managed mode: `GET /api/v1/users`, `GET /api/v1/users/{id}` and `GET /api/v1/roles`, read only, scope `users:read` (ui8kit/contract `d865cf6`: `user.schema.json`, `role.schema.json`). Users are the panel accounts (`admin_users`): display name, email, role, status and the sign-in identity (`password` with the login, `oidc` with the subject); never a password hash. Roles are `admin`, `editor` and `viewer` with the API scopes and panel capabilities each grants. A token created without a scope list does not get `users:read` (`AGENT_SCOPES`: every scope but `users:read` and `tokens:write`). Vendored contract moved to `d865cf6`; `scripts/contract-check.py` checks the three routes, a 404 against the shared `NotFound` response, and that no hash or secret is in the answers; `contract-check.sh` adds `users:read` and `$EXTRA_SCOPES`.

- Managed mode: `GET /api/v1/openapi.json` serves the ui8kit/contract `openapi.json` (every route with scope and response schema; `servers` `/api/v1`, no order routes) instead of the starter's short self-description, and the new `GET /api/v1/mcp-tools.json` the contract's `mcp-tools.json` (the tools `POST /mcp` implements, no `proposed` part); both vendored in ``crates/managed/contract`` at ui8kit/contract `1d1ee48` (`scripts/contract-sync.sh <commit>` moves the pin).
- `scripts/contract-check.sh` + `scripts/contract-check.py` (the same files in both starters): start a managed build on PostgreSQL and validate its real answers against the contract's response schemas (JSON Schema 2020-12), the manifest's Codex field types and media width/height; CI `postgres` runs it on the full and the headless build.
- Media: uploads store the image's pixel size (`media.width`, `media.height`, nullable `BIGINT`, new migration `0001_01_01_000101_add_media_dimensions` in the admin core), read from the PNG, JPEG or WebP header without decoding (`admin::support::image_size`), from the panel and from `POST /api/v1/media`. `GET|POST /api/v1/media` answer ui8kit/contract `media.schema.json` records with `width`, `height` and `created_at`.
- Managed mode: `POST /api/v1/tokens` and `DELETE /api/v1/tokens/{id}` (scope `tokens:write`), the same token create and revoke over REST as the Go twin.
- Headless builds: the Cargo feature `headless` leaves the admin panel out (no `/admin` routes, views or handlers, no first-admin seed, no Admin button); the public site, `/media/{file}`, the managed API and the tables stay. Corporate, blog and shop only: `headless` with `crm` or `kanban` is a build error. `HEADLESS=1` for `scripts/export-preset.sh`, `scripts/smoke.sh`, `scripts/managed-smoke.sh` and the Makefile; a headless export has `"mode": "headless"` and `"admin": null` in `buildy.template.json` (the repository's template says `"mode": "full"` and describes the headless variant). CI: job `headless` (clippy, tests, smoke, and a check that `headless,crm` and `headless,kanban` do not compile), `preset <p> alone (full|headless)`, and a headless managed-API smoke in `postgres`. `tests/headless.rs`.
- Managed API, so a headless site can do everything the panel does: `GET|POST /api/v1/content-types`, `GET|PUT|DELETE /api/v1/content-types/{id}` (new scopes `types:read`, `types:write`; the panel's field rules, shared through `admin::content_types::{FieldRow, build_fields, save, delete}`); entries of a runtime content type (kind = its slug) are written through `POST|PUT|DELETE /api/v1/entries` with `metadata["field:<name>"]`; `POST /api/v1/revisions/{id}/restore` (`entries:write`; a deleted entry is re-created with its id); `DELETE /api/v1/media/{id}` (`media:write`; the file and the row); `GET|PUT /api/v1/settings/{key}` (`settings:read|write`; `title`/`site_name` refused, the title is `SITE_NAME`). All in `openapi.json` (which now also lists `/media` and `/graph`). The manifest says `capabilities: ["read", "write"]` and gives runtime types the slug field (it keeps to Codex `manifest.schema.json`, which takes no other keys). `AGENT_SCOPES` (a token created without `--scopes`) includes the two new scopes. MCP tools are unchanged (the contract is buildytech/mcp).
- `ADMIN_ENABLED` (default `true`): `false` turns the panel off at run time in a full build (`/admin` answers 404, no Admin button; the API stays).
- `tests/route_guard.rs` also checks the route table with the managed add-on mounted: `/api/v1…` and `/mcp` have no session or CSRF middleware (Bearer tokens instead), and every write there answers 401 without a token.

### Changed

- Managed mode, `/mcp`: `buildy-mcp` is pinned by tag `v0.3.0` again (the same contract 0.3.0 as commit `1ffefbd`); contract re-vendored at ui8kit/contract `a929cbc` (`mcp-tools.json` `source` names the tag).
- Managed mode, commerce: `orders:read` is never given to a token created without a scope list (`AGENT_SCOPES`, `managed:token-create` without `--scopes`), so an agent token cannot read customer emails over REST or MCP; name `orders:read` to read orders (ui8kit/contract `EXPLICIT_SCOPES_V1`).
- Managed mode: `GET /api/v1/manifest` gives every field a Codex field type, as ui8kit/contract `CONTENT_FIELD_MANIFEST_V1` projects the panel types (`url` is `string` + rule `fastygo.codex/uri`, `money` is `number` + rule `fastygo.codex/money`, `email`/`date`/`image`/`file`/`slug`/`color` are `string` + `ui_hint`, `relation_many` is `relation` + `ui_hint: "many"`); a select lists its `options` and a required field says so. The built-in kinds' metadata follows (`integer`, `media`, `href`, `id`, `date` were not Codex types). **Breaking for API readers** that matched the old panel type names in the manifest; the panel is unchanged.
- `crates/admin`: the admin-tables migration, `GET /media/{file}` and `admin:user` moved to a new provider `admin::AdminCore`, registered in every build; `admin::AdminPanel` adds only the panel. `media_dir`, `media_file`, `query_pairs` and `urldecode` moved from `admin::http` to `admin::support`.
- `docs/parity.md`: the managed-mode row no longer says the starters are updated "independently, Go first"; it states the Rust-first rule. Admin-save revisions and the content of `get_dictionary`, which only the Go twin has, moved to the single **Pending in Rust** row.
- Upgraded laravel-rust from 0.2.0 to 0.3.0 (`sqlx` replaced by the framework's own driver layer). **Breaking for projects made from this starter:**
  - Migrations take `&mut laravel::db::Transaction<'_>` instead of `&mut AnyTransaction<'_>` (the 10 migration files in `database/`, `crates/admin` and `crates/managed`). `AnyRow` is now `Row`, `AnyConnection` is `Connection`.
  - A missing or mismatched CSRF token now gets `403 Forbidden` with the header `X-CSRF-Error: token-mismatch` instead of `419`. Clients that checked for `419` must check the header.
  - The server closes connections that send no request for 75 s (`SERVER_IDLE_TIMEOUT`, `0` disables). `deploy/Caddyfile.example` sets Caddy's upstream `keepalive 60s` below that.
- `docs/laravel-rust-gaps.md` re-checked for 0.3.0: the error-page CSP nonce is partial (only when the app sets a nonce), the driverless-package build still fails (now on the empty driver enums), the other gaps are unchanged.

- Managed mode, `/mcp`: the tools, scopes, presets and transport come from the shared contract crate `buildy-mcp` (buildytech/mcp, git tag `v0.1.0`, allowed in `deny.toml`); tool names, arguments and scopes are unchanged. CI runs the contract's conformance suite at the pinned tag.
- Managed mode: `update_settings` accepts an empty `description` (the Go twin's behavior).

### Added

- Managed mode: `create_comment` (MCP, `comments:write`) and `POST /api/v1/comments` (an approved comment on a post); services take product metadata (`stage`, `action_label`, `action_href`, `secondary_action_label`, `secondary_action_href`; links relative or http(s)); the manifest lists every kind's metadata keys (fields with `namespace: "metadata"`). Third add-on migration (service action columns).

- Managed mode, `/mcp`: `POST /mcp` JSON-RPC (initialize, ping, tools/list, tools/call, batches) with 27 tools over the same scopes as `/api/v1`; the REST reads moved into `reads.rs` so both share them.
- Managed mode, media and graph: `POST /api/v1/media` (multipart or JSON base64; PNG, JPEG, WebP; 5 MB), `GET /api/v1/media`, `GET /api/v1/graph` (scope `graph:read`).

- Managed mode, writes: `POST|PUT|PATCH|DELETE /api/v1/entries`, terms, comments, `PUT /menus/primary` and `/settings`, each save bumping `version` and keeping a revision (`GET /api/v1/revisions`), last-write-wins or strict (`BUILDY_STRICT_VERSIONS=1`, 409 with a diff). Second add-on migration (versions, `revisions`). `scripts/managed-smoke.sh` covers it on PostgreSQL.
- BuildY managed-mode add-on `crates/managed` (`docs/managed.md`): on a PostgreSQL project with
  `BUILDY_MANAGED=1` the site serves the read-only contract API under `/api/v1` (Codex v0.4.0:
  manifest, entries, terms, taxonomies, comments, menus, settings, dictionary, openapi) and API
  tokens (`managed:token-create|list|revoke`, SHA-256 hashes only; `entries:read` shows drafts).
  Without the flag, or on SQLite, nothing is registered. `scripts/managed-smoke.sh` checks it in
  the CI `postgres` job.
- Rust is the reference for the Go twin: rule in `AGENTS.md`; `docs/parity.md` rewritten as one
  file shared by both repositories (what is the same, and every difference with its reason).
- `deploy/README.md` section "Database: SQLite (default) or PostgreSQL", `pg_dump` backups in
  `deploy/backup.sh`, database lines in `deploy/site.env.example` (from the Go starter).
- `public/favicon.ico`.
- `scripts/css.sh` checks the pinned Tailwind 4.3.5 binary against its official SHA256
  (`TAILWIND_SHA256` to override); `make css-check`, and `make verify` / `scripts/verify.sh` run it.
- `theme.js` honours `?theme=dark|light` (links, headless screenshots).
- UI8Kit contract v0.6.0 rules (`00-ui8kit-core`…`05-checks-baselines`) and `ui8kit-*` skills
  vendored unchanged into `.cursor/` (`.cursor/UI8KIT-CONTRACT.md`).
- `tests/schema.rs`: pins column types, foreign-key delete actions and unique indexes produced by
  the migrations; `docs/parity.md` (features the Rust and Go starters keep in common).
- CHANGELOG, SECURITY, CONTRIBUTING, CODEOWNERS, `.editorconfig`, `.gitattributes`, `docs/RELEASING.md`.
- Development-status notice in the README.
- UI8Kit layer: generated `crates/ui8kit` (ui8kit_minijinja 3.6.1), Tailwind v4 CSS built from
  `crates/ui/styles/` (`make css`), ui8px 0.4 gate on the kit layer (`make ui8px`, 0 violations),
  CI job `ui8kit`, `docs/ui8kit.md`.
- `/ui8kit` showcase page with 10 registry blocks.
- New macros: `ui.help`, `ui.prose`, `ui.skip_link`, `ui.theme_toggle`, `ui.nav_link`, and class
  helpers `ui.button_class`, `ui.input_class`, `ui.select_class`, `ui.badge_class`; optional
  `cls` argument on `ui.button` and `ui.input`.
- Dark mode follows the system until toggled; the toggle sets `aria-pressed`.

### Changed
- ui8px 0.5.0 built from commit `7e5eb9a` (SHA checked); the gate covers the kit layer and every
  view (`resources/views`, `crates/admin/views`, `crates/ui/views`) at 0 violations; variant names
  move into `{% set %}` before the class value; app-level policy deltas listed in `docs/ui8kit.md`.
- Smoke test and the Windows CI job open `/ui8kit`; `scripts/css.sh --check` removes its temp file.
- The content-type field repeater clones its `<template>` row instead of inserting HTML strings.
- `docs/presets/*.md` point at the builder migrations instead of the removed `database/sql` files.
- **Breaking:** all migrations (`database/migrations/*.rs` and `fasty-admin`'s) are rewritten on the
  Laravel Rust schema builder (`tx.schema().create(..)`); `database/sql/*.sql`,
  `crates/admin/database/sql/` and `admin::migrate::run_sql` / `statements` are removed (the
  module now has the `id` and `timestamps` column helpers). The resulting schema is the same on
  SQLite and PostgreSQL (same tables, columns, defaults, uniques, indexes and foreign keys);
  only the names of the auto-generated unique indexes change (`*_key` / `sqlite_autoindex_*` →
  `{table}_{column}_unique`) and SQLite now declares counters as `integer` instead of `bigint`.
  Migration file names are unchanged, so an existing database keeps working. New migrations must
  use the builder (`docs/contracts.md`, `AGENTS.md`).
- Issues, wiki, discussions and projects are disabled; only private vulnerability reports are open.
- The 17 `ui.*` macros are rebuilt on UI8Kit primitives with the same names and positional
  arguments; site and admin layouts and screens use token classes. Buttons and inputs are 40px
  high. Icons are Lucide (`ui::icons` keeps aliases for the old names).
- `cargo fmt`, `clippy` and tests are scoped to the starter crates (the generated crate is excluded).

### Breaking
- **`crates/ui/public/ui.css` is removed**; link `asset_path('ui8kit', 'ui8kit.css')`
  (`/vendor/ui8kit/ui8kit.css`) instead of `ui_asset('ui.css')`.
- **The old classes are gone**: `ui-*` (`ui-btn`, `ui-card`, `ui-input`, `ui-badge`, `ui-help`, ...),
  `stack-*`, `grid-2/3/4`, `container`, `site-section`, `site-hero`, `text-muted`, `mono`,
  `skip-link`. Use Tailwind token utilities or the `ui.*_class` helpers.
- **Macro API**: `attrs` on `ui.button` / `ui.input` must not contain `class` (use `cls`);
  `ui.select(..., multiple=true)` no longer renders the empty option; the markup and DOM of every
  macro changed (data-slot attributes, no `ui-*` hooks).
- **Theme toggle**: `data-theme-toggle` is now `data-ui8kit="theme-toggle"` (or `ui.theme_toggle()`).

## [0.2.0] - 2026-12-05

Upgrade the starter to laravel-rust 0.2.0 and harden the template for agent-driven work.

### Added
- Markdown editor with sanitized preview (http/https/mailto/tel links only).
- Generated production admin password; the login rejects the literal `password` in production.
- Atomic shop checkout, cart write throttle, stable blog tag order.
- Workspace lints (clippy ownership/unwrap, `unsafe_code` deny), API docs, agent and reviewer docs.
- Tests: route/permission matrix, shop and board property tests, HTML snapshots.
- CI: nextest, cargo-deny, cargo-machete, MSRV, coverage floors, Windows and PostgreSQL smoke, tag/version gate.

### Changed
- Upgraded laravel-rust to 0.2.0 (module-level `migrations!` declarations).
- Root-relative UI asset URLs with optional `ASSET_URL` prefix; a11y and CSS preview fixes.
- The systemd unit runs migrate/seed before serve (12-factor release step).
- Dependabot keeps its config but opens no PRs (main-only workflow).

## [0.1.0] - 2026-12-04

### Added
- Cargo workspace with a UI kit crate, a Filament-style admin panel crate and the `corporate` preset.
- `crm`, `kanban`, `blog` and `shop` presets with smoke tests.
- Agent-ready template: AGENTS.md, rules, skills, docs, CI, deploy files, BuildY manifest.
- CI with a PostgreSQL smoke job; release workflow building binaries for Linux, macOS and Windows.

[Unreleased]: https://github.com/fastyrusty/starter/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/fastyrusty/starter/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/fastyrusty/starter/releases/tag/v0.1.0
