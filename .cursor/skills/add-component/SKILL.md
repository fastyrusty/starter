---
name: add-component
description: Add a reusable UI kit component (MiniJinja macro on UI8Kit primitives, token classes, 8+4 spacing). Use when a pattern repeats across templates.
---

# Add a UI component

1. Macro in `crates/ui/views/components.html`, built from UI8Kit primitives
   (`kit.box`, `kit.text`, `kit.link`, ... from `{% import "ui8kit.html" as kit %}`, all
   `(p={...}, children="")`) and styled parts (`{% with p = {...}, children = x %}{% include
   'compose/<part>.html' %}{% endwith %}`; parts live in `crates/ui8kit/templates/compose/`):
   ```jinja
   {%- macro steps(items, current=0) -%}
   {%- set body -%}
   {%- for item in items -%}
   {%- set label %}{{ item }}{% endset -%}
   {{ kit.box({'Tag': 'li', 'Class': 'text-foreground font-semibold' if loop.index0 == current else 'text-muted-foreground'}, children=label) }}
   {%- endfor -%}
   {%- endset -%}
   {{ kit.box({'Tag': 'ol', 'Class': 'flex gap-4 text-sm'}, children=body) }}
   {%- endmacro -%}
   ```
   Rules: no bare HTML and no `style=`; user values reach `children` only through
   `{% set x %}{{ value }}{% endset %}` (escaped); fixed words come from `ui_text`
   (`crates/ui/src/text.rs`); no kwargs into `kit.*`; guard optional keys (SemiStrict).
   Use `{% if caller is defined %}{{ caller() }}{% endif %}` for slots.
2. Classes: Tailwind v4 token utilities only (`bg-card`, `border-border`,
   `text-muted-foreground`, ...), spacing on the 8+4 scale (`gap-2` = 8px, `p-4` = 16px,
   `gap-6` = 24px; 4px steps only inside controls), Lucide icons via `ui::icons`. Brand colours
   only by overriding shadcn variables in `crates/ui/styles/brand.css`. Never edit `crates/ui8kit/**`.
3. Behaviour (optional) in `crates/ui/public/ui.js`, attribute-driven (`data-steps`), no globals.
4. Use it: `{% import "ui::components" as ui %}` then `{{ ui.steps(["Cart", "Details", "Done"], 1) }}`.
5. Add an escaping case to `crates/ui/src/render_tests.rs`, then `make css` (rebuilds
   `crates/ui/assets/ui8kit.css`), `make ui8px` (0 violations) and `make verify`.
