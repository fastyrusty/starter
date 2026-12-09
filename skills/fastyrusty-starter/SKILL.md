---
name: fastyrusty-starter
description: Work on a FastyRusty site (Laravel Rust single binary with SQLite, MiniJinja UI kit on UI8Kit and an admin panel). Use for any change in this repository.
---

# FastyRusty starter

1. Read `AGENTS.md` in the repository root first. It lists the presets, the layout, the hard
   rules and the commands.
2. Pick the matching recipe in `.cursor/skills/`: `add-resource`, `add-page`, `upgrade-laravel-rust`,
   `add-content-type`, `add-field-type`, `add-component`, `build-test-lint`; for UI8Kit blocks and
   checks the vendored contract skills `ui8kit-new-block`, `ui8kit-rule-checks`, `ui8kit-spacing-ui8px`.
3. Per-preset details are in `docs/presets/<preset>.md`; storage contracts in
   `docs/contracts.md`; admin API in `docs/admin.md`.
4. A **headless** site (Cargo feature `headless`, `buildy.template.json` `"mode": "headless"`)
   has no `/admin`: change content through the managed API (`docs/managed.md`), not the panel,
   and never put panel-only code outside `#[cfg(not(feature = "headless"))]`
   (`docs/admin.md`, "Without the panel"). A change near the panel also needs
   `make clippy test HEADLESS=1 PRESET=blog` (any of corporate, blog, shop).
5. Before you finish run `make verify` (or `scripts/verify.sh`) and fix everything it reports.
