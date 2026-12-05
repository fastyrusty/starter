# Architecture

A map for people and agents: where things live and how one request becomes HTML. Laravel
Rust does the heavy lifting; the starter adds a thin layer in Laravel's own shape
(controller → request → policy → model), with no wrappers around the framework.

## Process start

```
site [flags] [command]
 └─ src/main.rs            mimalloc, then boot::prepare(args)
     └─ src/boot.rs        --preset/--port/--host/--data-dir → env; data dir; APP_KEY file;
                           APP_URL default; when serving and AUTO_MIGRATE≠false: runs
                           `site migrate --force` and `site db:seed --force` as child processes
     └─ app::configure()   src/app.rs: providers, views, middleware, routes (below)
     └─ Laravel CLI        serve | dev | migrate | migrate:status | db:seed | admin:user | route:list
```

Production with systemd runs migrations as a separate `ExecStartPre` step and serves with
`AUTO_MIGRATE=false` (`deploy/site.service`).

## Wiring (`src/app.rs`)

| Piece | What | Where |
|---|---|---|
| Migrations | `laravel::db::migrations!` over `database/migrations/*.rs`, each creates tables with the schema builder (no raw SQL) | `database/` |
| Providers | `ui::UiServiceProvider` (views `ui::`, `markdown`/`money` filters, `/vendor/ui/` assets); `admin::AdminPanel` (panel built by `presets::panel`) | `crates/ui`, `crates/admin` |
| Views | namespace `site` → `resources/views/` (embedded) | `resources/views/` |
| Middleware | trusted proxies from `TRUSTED_PROXIES`; Laravel's web stack: cookies, session, CSRF (`PreventRequestForgery`) | framework |
| Routes | `presets::routes(route, preset)` → `site::routes` + the preset's `routes()`; `/healthz` | `src/presets/` |

## One request

```
GET /posts/one-binary
 → web middleware: EncryptCookies → StartSession → PreventRequestForgery (writes only)
 → route → handler  src/presets/blog.rs::show          (the "controller")
     input:  Params / request.validate::<T>()           (the "request": #[laravel::input] struct)
     authz:  RequireAdmin middleware + policies          (the "policy": crates/admin/src/auth.rs)
     data:   db::table(..) via src/data.rs helpers       (the "model": plain rows as JSON)
     rules:  multi-row writes in db::transaction         (shop: src/presets/shop/checkout.rs)
 → site::render(session, "site::blog.show", "/", json!({...}))   src/site.rs adds layout data
 → MiniJinja template resources/views/blog/show.html, extends site::layout, ui:: macros
 → HTML
```

Admin requests go the same way through `crates/admin/src/http.rs` (`/admin/...`, behind
`RequireAdmin`), with forms and tables declared per preset in `panel()` and validated by
`Resource::input::<T>()`.

## Where to change what

| I want to… | Touch | Check with |
|---|---|---|
| a public page | handler + route in `src/presets/<p>.rs`, template in `resources/views/<p>/` | `tests/presets.rs`, `make snapshots` |
| an admin resource | builder migration, input struct, `panel()` in the preset | `tests/presets.rs` |
| who may do what | policies in `crates/admin/src/auth.rs` | `tests/permissions.rs` (matrix), `tests/route_guard.rs` |
| order rules | `src/presets/shop/checkout.rs` only | property tests in that file |
| a UI component | macro in `crates/ui/views/components.html` on UI8Kit primitives, token classes, `make css` | `crates/ui/src/render_tests.rs`, snapshots, `make ui8px` |
| a framework gap | one place, listed in `docs/laravel-rust-gaps.md` | the test next to it |

## Crates

| Crate | Lib name | Role | Depends on |
|---|---|---|---|
| `fastyrusty-starter` | `app` | binary `site`, presets, site pages, seeders | `laravel-rust`, `fasty-admin`, `fasty-ui` |
| `crates/admin` | `admin` | panel: resources, forms, tables, policies, content types, media | `laravel-rust`, `fasty-ui` |
| `crates/ui` | `ui` | MiniJinja macros, CSS/JS, `markdown()`, `money()`, asset URLs | `laravel-rust`, `pulldown-cmark`, `ammonia` |

Editing a preset or template rebuilds only the root crate (about a second for `cargo check`).
Editing `crates/admin` rebuilds admin and the root crate. Further splitting (one crate per
preset) is deferred: the root crate checks in under a second, so it would add ceremony
without a measurable gain.

## Build speed

- `make check PRESET=shop` while editing (one preset, type-check only); `make test-preset`
  for its tests; `make verify` once before committing.
- Dev profile: line tables only for our code, no debug info for dependencies.
- Linker: Rust ≥ 1.90 uses `lld` on x86_64 Linux by default. `mold` is optional, set it
  locally in `~/.cargo/config.toml` (not in the repo, CI does not need it):

  ```toml
  [target.x86_64-unknown-linux-gnu]
  rustflags = ["-C", "link-arg=-fuse-ld=mold"]
  ```
- CI caches `target/` per job (`Swatinem/rust-cache`) and runs tests with `cargo nextest`.
