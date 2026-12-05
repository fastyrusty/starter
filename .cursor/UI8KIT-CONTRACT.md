# UI8Kit contract rules and skills (vendored)

These files are copied unchanged from `github.com/ui8kit/contract`, tag `v0.6.0`,
commit `9f4dad6797c5af08b3fcc6550f695a4d4dace415` (`.cursor/rules/` and `.cursor/skills/`), on 2026-12-05.
`10-contract-package.mdc` is not copied: it governs the contract package itself.

Do not edit them here; update by copying a newer contract tag and refreshing this list.
They are written for the whole UI8Kit family (Svelte, React, Go templates, MiniJinja…), so some paths
(`packages/…`, `codegen-x`) do not exist in this repo. Where this starter deviates, the deviation
is recorded with its status in [`docs/ui8kit.md`](../docs/ui8kit.md) (owner permission, raw tags,
exceptions pending contract confirmation, ARIA states without a prop, ui8px deviations).
The starter's own rules (`00-starter`, `10-admin`, `20-views-ui`, `30-database`, `40-rust-ownership`) and
skills (`add-page`, `add-resource`, `build-test-lint`, `upgrade-laravel-rust`, `add-component`, `add-content-type`, `add-field-type`) sit next to them.

| File | sha256 |
|------|--------|
| `rules/00-ui8kit-core.mdc` | `8c3faf0cf6a66722b7264ca4d933691a88c081d53ff037092ad98f6e83cb2ae3` |
| `rules/01-block-root.mdc` | `2d4e8996ff50375f4046c5b153987d0fd2645e642881bac0a1bbdd51736b72db` |
| `rules/02-primitives-html-aria.mdc` | `3a5e39191bd74b1f5c68def9c9e1e3f9d8f491900c48c30ebfccddbc274c04e5` |
| `rules/03-style-8-4-tokens.mdc` | `30293ab49113dc6d2bdd83efd2d5e9c7555201612bb5139cfa3681e416176243` |
| `rules/04-text-from-content.mdc` | `6397dae8e29a1b489a9ab4e892b6b5dc0ff9f23bb43c976808d40cf3a1d32326` |
| `rules/05-checks-baselines.mdc` | `6459fc77e7fe0f2a35e9e67c12bf561f5f7d5aa0d46e63756d6907ce605c5cb4` |
| `skills/ui8kit-new-block/SKILL.md` | `38c7e4fe7252eb0e75abe30d815b3f9fcc68882167546d820b86b265c32f84a9` |
| `skills/ui8kit-rule-checks/SKILL.md` | `38bbda9faefe466e40bc083a6672a15c999d8942be83f275447a761bb1306d3d` |
| `skills/ui8kit-spacing-ui8px/SKILL.md` | `2bc670b308b5c11a95aad9b7516538d2f6ecffa2b4a49bdd3709723ef1a972a6` |
