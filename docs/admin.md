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

`text`, `email`, `url`, `textarea`, `markdown`, `number` (`min`, `max`), `money` (cents),
`select(name, choices)`, `relation(name, table, label_column)`,
`relation_many(name, table, label_column)` (JSON array of ids), `boolean`, `date`,
`datetime`, `image` / `file` (a `/media/...` path or an https URL; pick from the media
library), `slug(name, source)` (auto-filled, unique), `json` (validated), `color` (`#rrggbb`).
Builders: `.label()`, `.required()`, `.help()`, `.placeholder()`, `.max_length()`,
`.unique()`, `.wide()` (full row), `.default_value()`.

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
...). They use the UI kit (`ui::components`). Override by editing these files; the panel is
part of this repository, not a dependency.
