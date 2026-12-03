---
name: add-component
description: Add a reusable UI kit component (MiniJinja macro + CSS on the 8px scale). Use when a pattern repeats across templates.
---

# Add a UI component

1. Macro in `crates/ui/views/components.html`:
   ```jinja
   {%- macro steps(items, current=0) -%}
   <ol class="ui-steps">
     {%- for item in items %}<li class="ui-steps__item{% if loop.index0 == current %} is-current{% endif %}">{{ item }}</li>{% endfor -%}
   </ol>
   {%- endmacro -%}
   ```
   Accept `attrs={}` and merge with `attributes(attrs).merge(class="...")` when callers need
   extra attributes. Use `{% if caller is defined %}{{ caller() }}{% endif %}` for slots.
2. CSS in `crates/ui/public/ui.css`, using tokens (`var(--border)`, `var(--muted)`, ...) and the
   spacing variables: `--s-1` = 8px, `--s-2` = 16px, `--s-3` = 24px, `--s-4` = 32px ...;
   `--s-h` (4px) only inside controls. No inline styles, no external fonts.
3. Behaviour (optional) in `crates/ui/public/ui.js`, attribute-driven (`data-steps`), no globals.
4. Use it: `{% import "ui::components" as ui %}` then `{{ ui.steps(["Cart", "Details", "Done"], 1) }}`.
5. Debug builds read embedded files from disk, so `make dev` picks up template and CSS changes
   on reload; release builds embed them. Run `make verify`.
