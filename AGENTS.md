# AGENTS.md — fastyrusty/starter

- **Single source of truth:** `entity/starter-cms.entity.json` conforming to `smarty-cab/entity` v3 (`urn:smarty-cab:entity:3`).
- **Parity rule:** `fastyrusty/starter` is the reference. Mirror every change 1:1 in `fastygo/laravel-starter` and keep `docs/parity.md` byte-identical.
- **Branching:** Work on `main` only; never open PRs. Keep `.github/dependabot.yml` at `open-pull-requests-limit: 0`.
- **Security:** Never expose `password_hash`. Keep `orders:read`, `users:read`, and `tokens:write` explicit-only (never in default agent scopes).
- **UI:** MiniJinja + UI8Kit (8+4 spacing). Raw HTML is allowed where UI8Kit primitives are missing.
- **Verification before commit:**
  - `cargo test --workspace`
  - `cargo clippy --no-deps --all-targets -- -D warnings`
  - `cargo build --features headless`
  - `cargo build --features postgres`
