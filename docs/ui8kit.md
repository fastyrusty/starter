# UI8Kit layer

The UI kit (`crates/ui`) is built on [UI8Kit](https://github.com/ui8kit/contract) primitives
for MiniJinja. Three layers, as in the contract:

| Layer | Where | Rules |
| --- | --- | --- |
| Primitives | `crates/ui8kit/` (`ui8kit_minijinja` 3.6.1, generated) | never edited by hand |
| Blocks | `crates/ui/views/components.html` (`ui.*`), `icons.html`, `/ui8kit` showcase | primitives only, token classes, 8+4 spacing, ui8px gate at 0 |
| Apps | `resources/views/**`, `crates/admin/views/**`, both layouts | token classes; raw HTML and ui8px deviations allowed |

## Install and upgrade

```sh
npx ui8kit@3.6.1 check   # 393 items, 425 files; CI runs this
npx ui8kit@3.6.1 add ... # regenerate crates/ui8kit (see ui8kit.config.json / ui8kit.lock.json)
make css                 # crates/ui/styles/*.css -> crates/ui/assets/ui8kit.css (Tailwind 4.3.5 standalone)
make ui8px               # ui8px 0.4.0 (built from github.com/ui8kit/ui8px-cli) on the kit layer, max 0
```

`crates/ui8kit` is a workspace member through the path dependency, so `fmt`, `clippy` and the
tests are scoped to our crates (`-p ...` / `--exclude ui8kit_minijinja`, clippy `--no-deps`);
cargo prints a harmless `missing [lints]` note for the generated manifest.

## Wiring

- `crates/ui/Cargo.toml`: `ui8kit_minijinja = { path = "../ui8kit" }`.
- `fasty_ui::register`: `app.views().minijinja(ui8kit_minijinja::register)`,
  `app.routing().assets("ui8kit", laravel::embed!("assets"))`, global `ui_text`.
- Layout: `<link href="{{ asset_path('ui8kit', 'ui8kit.css') }}">` and `theme.js` (applies the
  saved or system theme before paint), `ui.js` (behaviours, theme toggle with `aria-pressed`).

## CSS

`crates/ui/styles/index.css` imports `theme.css` and `kit.css` (unchanged from the registry),
`brand.css` (brand: shadcn variables only, plus `--success`/`--warning`/`--info` tokens) and
`app.css` (base type, the admin `.app-table` and the kanban board). `@source` covers the whole
of `crates/ui8kit`, the kit views, the admin views, `resources/views` and `src`. The built file
is committed and embedded; CI fails when it is stale (`scripts/css.sh --check`).

## ui8px

`.ui8px/policy` is `ui8px init --preset ui8kit` plus a few allowed tokens (tinted status
colours, `border-b`/`border-t`, `resize-y`, `font-mono`, `cursor-pointer`).
`scripts/ui8px-extract.py` lifts class literals out of the macros (`{'Class': '...'}`, which
ui8px 0.4 does not read) into `.ui8px/extract/`; `scripts/ui8px.sh` lints that and
`crates/ui8kit`. Result: 0 violations.

App screens are not gated. Their report-only `UI8PX002` findings are allowed deviations:
`app-table`, `kanban*`, `overflow-x-auto`, `uppercase`, `accent-primary`, `antialiased`,
`lg:grid-cols-[256px_1fr]` (admin grid), plus variant names (`outline`, `sm`, ...) that the
scanner reads from macro arguments.

## Raw HTML that stays

- `ui::layout`: `html`, `head`, `meta`, `title`, `link`, `script`, `body`.
- Site layout, admin layout, `/ui8kit`: `<main>` (a `{% block %}` cannot sit inside a primitive's
  `{% call %}`); admin layout also the grid and content-column `div`s.
- App screens (`resources/views/**`, `crates/admin/views/**`) keep their HTML; only the class
  vocabulary moved to tokens. Retagging them onto primitives is future work.
