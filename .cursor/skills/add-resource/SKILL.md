---
name: add-resource
description: Add an admin resource (a table with form, list, filters and actions) to a preset. Use when the user wants a new entity managed in /admin.
---

# Add an admin resource

Example: an `events` resource in the `corporate` preset.

1. **Schema.** Create `database/sql/events.sql`:
   ```sql
   -- Preset: corporate. Events.
   CREATE TABLE events (
       id TEXT PRIMARY KEY,
       title TEXT NOT NULL,
       slug TEXT NOT NULL UNIQUE,
       starts_on TEXT,
       price_cents BIGINT,
       status TEXT NOT NULL DEFAULT 'draft',
       created_at TEXT NOT NULL,
       updated_at TEXT NOT NULL
   );
   ```
   and `database/migrations/2026_12_10_120000_create_events_table.rs` (timestamp later than existing files):
   ```rust
   use laravel::db::AnyTransaction;

   pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
       admin::migrate::run_sql(tx, include_str!("../sql/events.sql")).await
   }
   ```
2. **Typed input** in `src/presets/corporate.rs`:
   ```rust
   #[laravel::input]
   #[validate(anyone)]
   #[derive(Serialize)]
   pub struct EventInput {
       #[validate(required, max_length(160))]
       pub title: String,
       pub slug: Option<String>,
       pub starts_on: Option<String>,
       pub price_cents: Option<String>, // money arrives as text, coerce() stores cents
       #[validate(required, one_of("draft", "published"))]
       pub status: String,
   }
   ```
3. **Resource** in the preset's `panel()`:
   ```rust
   .resource(
       Resource::table("events")
           .icon("star").group("Site").sort(5)
           .public_url("/events/{slug}")
           .input::<EventInput>()
           .form(Form::new().fields([
               Field::text("title").required(),
               Field::slug("slug", "title"),
               Field::date("starts_on"),
               Field::money("price_cents").label("Price"),
               Field::select("status", choices(PUBLISH)).required().default_value("draft"),
           ]))
           .columns(Table::new()
               .column(Column::text("title").sortable().searchable())
               .column(Column::date("starts_on").sortable())
               .column(Column::badge("status").tones(&[("published", "success")]))
               .filter(Filter::select("status", choices(PUBLISH)))
               .bulk(Action::set("publish", "Publish", "status", "published"))),
   )
   ```
   Icons: see `crates/ui/views/icons.html` (`paths` keys).
4. **Seed** (optional): add rows in the preset's `seed()`; keep it idempotent.
5. **Test** in `tests/presets.rs` (inside `#[cfg(feature = "corporate")]`):
   ```rust
   app.post("/admin/r/events").with_session(admin_session(&id))
       .form([("title", "Launch"), ("status", "published")]).await.assert_redirect();
   ```
6. Run `make verify` and `make smoke PRESET=corporate`.

Notes: the URL slug is the table name with `_` → `-` (`/admin/r/team-members`); change it
with `.slug("...")`. `.read_only()` makes a list-only resource. Delete is admin-only.
