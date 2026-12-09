# Admin panel (`crates/admin`)

A Filament-style panel rendered on the server with MiniJinja. Everything is declared in Rust
in the preset's `panel()` function.

```rust
Panel::new("Fasty Studio")
    .link("View site", "/", "globe")
    .widget(Widget::count("Leads", "leads"))
    .widget(Widget::stat("Revenue", || async { Ok("$1,200.00".into()) }))
    .resource(
        Resource::table("services")          // SQL table; URL /admin/r/services
            .label("Service", "Services")
            .icon("zap").group("Site").sort(2)
            .public_url("/services/{slug}")  // "open on site" link per row
            .input::<ServiceInput>()         // typed #[laravel::input] validation
            .form(Form::new().fields([
                Field::text("title").required(),
                Field::slug("slug", "title"),
                Field::money("price_from_cents").label("Price from"),
            ]))
            .columns(Table::new()
                .column(Column::text("title").sortable().searchable())
                .column(Column::money("price_from_cents"))
                .filter(Filter::select("status", choices(&[("draft", "Draft"), ("published", "Published")])))
                .bulk(Action::set("publish", "Publish", "status", "published"))
                .row_action(Action::set("feature", "Feature", "featured", 1))
                .sort("position", false)
                .per_page(20)),
    )
```

## Fields

`text`, `email`, `url`, `textarea`, `markdown` (editor with toolbar and Preview, see below), `number` (`min`, `max`), `money` (cents),
`select(name, choices)`, `relation(name, table, label_column)`,
`relation_many(name, table, label_column)` (JSON array of ids), `boolean`, `date`,
`datetime`, `image` / `file` (a `/media/...` path or an https URL; pick from the media
library), `slug(name, source)` (auto-filled, unique), `json` (validated), `color` (`#rrggbb`).
Builders: `.label()`, `.required()`, `.help()`, `.placeholder()`, `.max_length()`,
`.unique()`, `.wide()` (full row), `.default_value()`.

### Markdown editor

`Field::markdown` renders `ui.markdown_editor`: a monospace textarea; with JS, a toolbar
(bold, italic, heading, link, list, code; Ctrl+B, Ctrl+I, Ctrl+K) and Write/Preview tabs
(ARIA tabs, arrow keys). Preview sends `POST /admin/markdown/preview` (JSON `{"markdown": ".."}`,
`X-CSRF-TOKEN` header, admin session) and shows `{"html": ..}` rendered by `ui::markdown`, the
same pulldown-cmark + ammonia pipeline public pages use: raw HTML is shown as text, unsafe URL
schemes (`javascript:`, `data:`, ...) are removed, links get `rel="nofollow noopener noreferrer"`
and absolute `http(s)` links `target="_blank"`. Without JS the field is a plain textarea.
Help and validation errors are tied to every control with `aria-describedby`.

## Tables

Columns: `text`, `badge` (`.tones(&[("won", "success")])`, tones: success, info, warning,
danger, outline), `boolean`, `money`, `number`, `date`, `image`, `relation(name, table,
label)`. Search covers `searchable()` columns; sorting `sortable()` columns; `Filter::select`
and `Filter::boolean` add dropdowns; pagination is built in. Bulk actions default to delete.

## Saving

1. If the resource has `.input::<T>()`, `request.validate::<T>()` runs the struct's rules
   (errors go back to the form with old input).
2. `admin::values::coerce` checks every form field by kind and normalises it
   (`docs/contracts.md`); unique fields are checked against the table.
3. `admin::store::Source` inserts/updates with ULID ids and timestamps.

## Content types and media

`/admin/types` defines runtime types (admins only); records are listed like any resource
under "Content types" and validated by their field schema. `/admin/media` uploads files (10 MB
max; png, jpg, gif, webp, pdf, txt, csv, zip; SVG is refused because it can carry scripts) into `$APP_DATA_DIR/media`, served at `/media/{file}`.

## Templates

`crates/admin/views/` (`admin::layout`, `admin::resources.index`, `admin::resources.form`,
...). They use the UI kit (`ui::components`, built on UI8Kit; see `docs/ui8kit.md`). Override by editing these files; the panel is
part of this repository, not a dependency.

## Without the panel: `ADMIN_ENABLED` and headless builds

The crate has two providers. **`AdminCore`** is registered in every build: the `admin_*`
tables migration, the public `GET /media/{file}` route (uploads, also those made through the
managed API) and the `admin:user` command; its helpers are in `support.rs` (`media_dir`,
`media_file`, `query_pairs`, `urldecode`). **`AdminPanel`** adds the `/admin` routes and views.

- **Run time:** `ADMIN_ENABLED=false` (default `true`) makes `AdminPanel` skip its routes and
  views: `/admin…` answers 404, the public header has no Admin button (`site.admin_url` is
  empty), the API and `/media` stay.
- **Build time:** the Cargo feature `headless` (negative: it removes code) leaves `AdminPanel`,
  `admin::http`, `admin::panel`, the presets' `panel()` functions, the settings resource and the
  admin-only typed inputs out of the binary. The seeder creates no first admin (`site admin:user`
  still can, for a later full build on the same database). Only `corporate`, `blog` and `shop`
  build headless: `crm` and `kanban` sign in through `/admin/login`, and `headless` with either
  is a `compile_error!`.

| Build | Command |
|---|---|
| Full (default) | `cargo build` |
| Headless, one preset | `cargo build --no-default-features --features headless,blog` (or `make build HEADLESS=1 PRESET=blog`) |
| Headless, every allowed preset | `cargo build --no-default-features --features headless,corporate,blog,shop` |
| Headless export for BuildY | `HEADLESS=1 scripts/export-preset.sh blog /tmp/blog`: `default = ["blog", "headless"]`, `"mode": "headless"` and `"admin": null` in `buildy.template.json` |
| Managed + headless on PostgreSQL | add `laravel-rust/database-postgres,fasty-admin/postgres` |

Content of a headless site is edited through the managed API or `/mcp` (`docs/managed.md`).
Checks: `tests/headless.rs`, `HEADLESS=1 scripts/smoke.sh <preset>`, CI jobs `headless`,
`preset <p> alone (headless)` and the headless step of `postgres`.
