---
name: add-resource
description: Add an admin resource (a table with form, list, filters and actions) to a preset. Use when the user wants a new entity managed in /admin.
---

# Add an admin resource

Example: an `events` resource in the `corporate` preset.

1. **Schema.** Create `database/migrations/2026_12_10_120000_create_events_table.rs` (timestamp later
   than existing files) with the schema builder, never raw SQL:
   ```rust
   use admin::migrate::{id, timestamps};
   use laravel::db::AnyTransaction;

   // Preset: corporate. Events.
   pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
       tx.schema()
           .create("events", |table| {
               id(table);
               table.text("title");
               table.text("slug").unique();
               table.text("starts_on").nullable();
               table.big_integer("price_cents").nullable();
               table.text("status").default("draft");
               timestamps(table);
           })
           .await
   }
   ```
   Keep the column conventions of `docs/contracts.md` (text ULID keys and ISO timestamps, `big_integer`
   counters): not `ulid()`, `timestamps()`, `string()`. A foreign key is `table.text("x_id")` plus
   `table.foreign(["x_id"]).references("t", ["id"]).cascade_on_delete()`. Add the table to the
   expectations in `tests/schema.rs` (foreign keys, uniques) and run it on SQLite and PostgreSQL.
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
