# Changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). While the version is `0.x`,
any release may contain breaking changes.

> Pre-release software: the starter evolves together with Laravel Rust, which is not released yet.

## [Unreleased]

### Added
- CHANGELOG, SECURITY, CONTRIBUTING, CODEOWNERS, `.editorconfig`, `.gitattributes`, `docs/RELEASING.md`.
- Development-status notice in the README.

### Changed
- Issues, wiki, discussions and projects are disabled; only private vulnerability reports are open.

## [0.2.0] - 2026-12-05

Upgrade the starter to laravel-rust 0.2.0 and harden the template for agent-driven work.

### Added
- Markdown editor with sanitized preview (http/https/mailto/tel links only).
- Generated production admin password; the login rejects the literal `password` in production.
- Atomic shop checkout, cart write throttle, stable blog tag order.
- Workspace lints (clippy ownership/unwrap, `unsafe_code` deny), API docs, agent and reviewer docs.
- Tests: route/permission matrix, shop and board property tests, HTML snapshots.
- CI: nextest, cargo-deny, cargo-machete, MSRV, coverage floors, Windows and PostgreSQL smoke, tag/version gate.

### Changed
- Upgraded laravel-rust to 0.2.0 (module-level `migrations!` declarations).
- Root-relative UI asset URLs with optional `ASSET_URL` prefix; a11y and CSS preview fixes.
- The systemd unit runs migrate/seed before serve (12-factor release step).
- Dependabot keeps its config but opens no PRs (main-only workflow).

## [0.1.0] - 2026-12-04

### Added
- Cargo workspace with a UI kit crate, a Filament-style admin panel crate and the `corporate` preset.
- `crm`, `kanban`, `blog` and `shop` presets with smoke tests.
- Agent-ready template: AGENTS.md, rules, skills, docs, CI, deploy files, BuildY manifest.
- CI with a PostgreSQL smoke job; release workflow building binaries for Linux, macOS and Windows.

[Unreleased]: https://github.com/fastyrusty/starter/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/fastyrusty/starter/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/fastyrusty/starter/releases/tag/v0.1.0
