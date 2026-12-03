---
name: add-field-type
description: Add a new admin form field type (validation, storage, input markup). Use when existing field kinds (text, email, url, textarea, markdown, number, money, select, relation, relation_many, boolean, date, datetime, image, file, slug, json, color) do not fit.
---

# Add a field type

Example: `phone`.

1. `crates/admin/src/schema.rs`: add `Phone` to `enum FieldType`, to `FieldType::ALL`, to
   `as_str()` (`"phone"`), and a constructor in `field_ctor!` (`phone => Phone`).
2. `crates/admin/src/values.rs`, `fn check(field, text)`: validate and normalise, returning
   `Ok(Value)` or `Err(message)`, e.g. keep digits, `+`, spaces; reject other characters.
   If empty values should be `""` rather than `NULL`, add the kind to the text list in `coerce`.
3. `crates/admin/views/resources/field.html`: map the kind to an input, e.g.
   `{% elif f.kind == "phone" %}{{ ui.input(f.name, old(f.name, f.value), type="tel", id=fid) }}`
   (the template's loop variable is `f`, the control id is `fid`).
4. Content types pick it up automatically (`/admin/types` lists `FieldType::ALL`). For public
   rendering of content records, add a branch in `resources/views/content/show.html` if needed.
5. Unit test in `values.rs` `mod tests` (valid and invalid input), then `make verify`.
