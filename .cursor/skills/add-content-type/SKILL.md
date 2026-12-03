---
name: add-content-type
description: Create a runtime content type (records stored as JSON, validated by a field schema) from the admin or in seed code. Use for simple content that needs no custom page or SQL table.
---

# Add a content type

Content types live in `content_types` (schema as JSON) and their records in `content_records`
(`data_json`, plus `title`/`slug`/`status` mirrored into columns). No migration is needed.

**From the admin:** `/admin/types` → *New content type* → name, slug (`events`), fields
(name, label, type, required, options `a:A, b:B` for selects, relation `table.column` or
`type:slug.column`). A `status` select (draft/published) is added automatically. Records are
edited at `/admin/r/<slug>`; published records are public at `/c/<slug>` and `/c/<slug>/<id>`.

**From seed code** (inside a preset's `seed()`):
```rust
use admin::{Field, choices};
let fields = vec![
    Field::text("title").required(),
    Field::slug("slug", "title"),
    Field::date("starts_on"),
    Field::markdown("body"),
];
crate::data::insert("content_types", serde_json::json!({
    "slug": "events", "name": "Events", "icon": "star",
    "fields_json": serde_json::to_string(&fields).unwrap(),
})).await?;
```

Validation of records uses the same `coerce` as resources (types, required, options,
uniqueness). Use a real table + resource instead (skill `add-resource`) when you need
joins, SQL filtering on fields, or a custom public page. Check: `make verify`, then create a
record in `/admin/r/<slug>` and open `/c/<slug>`.
