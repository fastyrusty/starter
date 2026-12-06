#!/usr/bin/env bash
# Same as `make verify`, for environments without make.
# crates/ui8kit is generated (ui8kit_minijinja): it is not formatted or linted here.
set -euo pipefail
cd "$(dirname "$0")/.."
OURS=(-p fastyrusty-starter -p fasty-admin -p fasty-managed -p fasty-ui)
cargo fmt "${OURS[@]}" -- --check
cargo clippy --locked --workspace --exclude ui8kit_minijinja --all-targets --no-deps -- -D warnings
cargo test --locked --workspace --exclude ui8kit_minijinja
cargo build --locked
scripts/css.sh --check
echo "verify: OK"
