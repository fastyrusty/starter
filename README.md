# FastyRusty starter

> **Development status: raw, pre-release.** This starter is in active development and evolves
> together with [Laravel Rust](https://laravel.com/rust), which is not released yet (beta).
> The API, layout and data model may change without notice. Not for production use yet.
> Issues and pull requests are closed for now; report vulnerabilities via [SECURITY.md](SECURITY.md).

A website as **one Rust binary**: [Laravel Rust](https://laravel.com/rust) + SQLite +
server-rendered MiniJinja templates + a Filament-style admin panel. Templates, CSS and JS are
embedded, so you copy one file to a server and run it.

Five presets share the code. Pick one with `APP_PRESET` or `--preset`:

| Preset | What you get |
|---|---|
| `corporate` | services, cases, team, pages, contact form → leads |
| `blog` | Markdown posts, categories, tags, moderated comments |
| `shop` | catalog, session cart, checkout → orders (no payment) |
| `crm` | companies, contacts, drag-and-drop deals pipeline |
| `kanban` | boards, columns, drag-and-drop tasks |

Every preset includes `/admin` (resources with forms, tables, search, filters, sorting,
pagination, bulk and row actions, dashboard widgets), runtime **content types** (define
fields in the admin, records are validated by that schema and published at `/c/<type>`), a
media library, and local admin accounts with roles (`admin`, `editor`).

## Quick start

```sh
make dev PRESET=blog            # or: cargo run -- dev --preset blog --port 8000
open http://localhost:8000      # admin: /admin  (admin@example.com / password)
```

The first start creates `storage/app/database.sqlite`, runs the migrations and seeds demo
content. `GET /healthz` returns 200 when the server is ready.

A release binary works the same without a checkout:

```sh
make release
./target/release/site --preset shop --port 8080     # data in ~/.local/share/fastyrusty-site
./target/release/site admin:user me@example.com     # asks for the password
./target/release/site --help
```

A plain `site serve` runs with `APP_ENV=production`: the default password `password` does
not sign in there. Set `ADMIN_PASSWORD` (12+ characters) before the first start, or read the
generated one from `<data dir>/initial-admin-password`, then change it with `admin:user`.

## Develop

```sh
make verify       # fmt --check + clippy -D warnings + tests + build (run before every commit)
make test
make smoke PRESET=corporate   # curl end-to-end check against a running binary
make export PRESET=blog OUT=/tmp/my-blog   # single-preset project
cargo deny check  # advisories, licenses, sources (CI runs it; Dependabot is configured with PRs off)
```

Start with [`AGENTS.md`](AGENTS.md): layout, rules and recipes (also for AI agents).
More: [`docs/admin.md`](docs/admin.md), [`docs/contracts.md`](docs/contracts.md),
[`docs/auth.md`](docs/auth.md), [`docs/presets/`](docs/presets/),
[`docs/laravel-rust-gaps.md`](docs/laravel-rust-gaps.md), [`docs/parity.md`](docs/parity.md) (the Go twin).

## Repository

```
src/            app: boot, routes, presets (one module each), shared site helpers
crates/ui/      UI kit on UI8Kit: MiniJinja components, Lucide icons, Tailwind v4 CSS, vanilla JS
crates/ui8kit/  generated UI8Kit primitives (ui8kit_minijinja 3.6.1), never edited by hand
crates/admin/   admin panel crate: resources, fields, tables, policies, content types, media
database/       schema-builder migrations, seeders
resources/views public templates per preset
tests/          feature tests per preset
deploy/         systemd, Caddy, backups, deploy guide
```

CSS and JS are embedded and served at `/vendor/ui8kit/ui8kit.css` and `/vendor/ui/…`. Templates
use `asset_path()` / `ui_asset()` so the URL is root-relative (`/vendor/ui8kit/ui8kit.css?id=…`).
The CSS is built from `crates/ui/styles/` with standalone Tailwind v4 (`make css`); the
registry blocks are shown at `/ui8kit`. If a reverse proxy mounts the site under a
path prefix, set `ASSET_URL` to that prefix (no trailing slash), for example `/p/abc`.

## Deploy

See [`deploy/README.md`](deploy/README.md): binary + systemd (or Incus), Caddy for TLS,
SQLite data directory, backups. Tagging `v*` builds binaries for Linux, macOS and Windows
(`.github/workflows/release.yml`).

## License

MIT, © 2026 FastyRusty.
