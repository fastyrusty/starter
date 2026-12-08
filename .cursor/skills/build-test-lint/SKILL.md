---
name: build-test-lint
description: Build, run, test, lint and smoke-test the starter; fix common failures. Use before finishing any change and when a build or test fails.
---

# Build, test, lint

| Goal | Command |
|---|---|
| Fast loop while editing | `make check PRESET=shop`, then `make test-preset PRESET=shop` |
| Everything required | `make verify` (fmt --check, clippy -D warnings, tests, build) |
| HTML snapshots changed on purpose | `make snapshots`, then read `git diff tests/snapshots` |
| Route protection / permissions | `cargo test --test route_guard`, `cargo test --test permissions` |
| Coverage with floors | `make coverage` (needs `cargo-llvm-cov`) |
| Format | `make fmt` |
| Lint only | `make lint` |
| Tests | `make test`, one test: `cargo test --test presets blog_` |
| One preset alone | `cargo build --no-default-features --features blog` |
| Dev server | `make dev PRESET=shop PORT=8000` → http://localhost:8000, `/admin` (admin@example.com / password) |
| End-to-end curl | `make smoke PRESET=shop` |
| Release binary | `make release` → `target/release/site` |
| Fresh local data | `make clean-data` |

Low memory: `JOBS=2 make verify`. Offline: `cargo fetch --locked` first.

Common failures:

- `snapshot assertion for '…' failed`: the page HTML changed. If intended, `make snapshots`
  and commit the `.snap` diff; if not, fix the template. Random order in a list means a
  query without `order_by`.
- `unprotected routes:` from `route_guard`: add `RequireAdmin` / `Throttle` to the route.
- `used unwrap()/expect()` or `passed by value`: see `.cursor/rules/40-rust-ownership.mdc`.
- *`site::x/y` isn't a view name* — view names use dots: `site::x.y`.
- *`attributes` is view data here* — rename the data key.
- *undefined value* in a template — strict mode; use `is defined` or `|default`.
- *NOT NULL constraint failed* — give the field a `default_value`, or make the column nullable in a new migration.
- *400 Bad Request* in production — the request host differs from `APP_URL`.
- *403 with `X-CSRF-Error: token-mismatch` / CSRF* — the form lacks `{{ csrf_field() }}` or JS lacks the `X-CSRF-TOKEN` header.
- *address already in use* — another process holds the port; pick another `PORT`.
