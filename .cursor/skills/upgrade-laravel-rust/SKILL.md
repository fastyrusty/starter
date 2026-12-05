---
name: upgrade-laravel-rust
description: Bump laravel-rust in this starter to a newer release, apply its upgrade guide and re-check docs/laravel-rust-gaps.md. Use when asked to upgrade, update or bump Laravel Rust.
---

# Upgrade laravel-rust in the starter

1. Note the current version: `cargo pkgid laravel-rust`. Latest: `cargo info laravel-rust`.
2. Edit the single requirement in the root `Cargo.toml` (`[workspace.dependencies] laravel-rust`); keep
   `default-features = false` and every `features = [...]` list. Then `cargo update -p laravel-rust`.
   Cargo will not cross a `0.x` minor on its own, so the requirement must be edited by hand.
3. Read the new release's upgrade guide, after the bump: `docs/upgrade.md` in the matching tag of
   `laravel/rust-framework` (the framework also ships it in its docs; its `upgrading-laravel-rust`
   skill describes the generic procedure). Apply each section between the old and new version.
4. Search this repo for the APIs the guide names (`rg -n "migrations!" src crates`) and adapt `crates/ui`,
   `crates/admin`, `src/`, `database/` and `tests/`.
5. If the release touches the schema builder or migrations, rebuild a fresh SQLite file and a fresh PostgreSQL database and compare their schemas with the previous release (`docs/parity.md`). `make verify`, then `make smoke PRESET=<p>` for all five presets (also with `cargo build --release` and
   `BIN=target/release/site scripts/smoke.sh <p>`), and `scripts/export-preset.sh <p> /tmp/x.zip`.
6. Re-check every row of `docs/laravel-rust-gaps.md` against the new release: mark fixed ones and remove the workaround, keep
   the status column honest, and update the version in the title, `AGENTS.md` and `buildy.template.json`.
7. Commit to `main` only, as `Grok Bot <grokbot@users.noreply.github.com>`; CI (`ci.yml`) must be green. Do not tag a release unless asked.
