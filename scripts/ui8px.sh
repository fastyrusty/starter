#!/usr/bin/env bash
# The 8+4 gate (ui8px, max 0) for the block layer: the kit macros (crates/ui/views, mirrored into
# .ui8px/extract by scripts/ui8px-extract.py), the /ui8kit page and the generated kit crate.
# App screens (resources/views, crates/admin/views, the layouts) are brand level and not gated.
#
# ui8px 0.4 is built from github.com/ui8kit/ui8px-cli at a pinned tag (no npm registry package
# needed); set UI8PX="node /path/to/dist/index.js" to use another build.
set -euo pipefail
TAG="${UI8PX_TAG:-v0.4.0}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
if [[ -z "${UI8PX:-}" ]]; then
  DIR="target/tools/ui8px-cli-$TAG"
  if [[ ! -f "$DIR/dist/index.js" ]]; then
    rm -rf "$DIR"
    git clone -q --depth 1 --branch "$TAG" https://github.com/ui8kit/ui8px-cli "$DIR"
    (cd "$DIR" && npm ci --silent --no-audit --no-fund && npm run --silent build)
  fi
  UI8PX="node $DIR/dist/index.js"
fi
python3 scripts/ui8px-extract.py
$UI8PX lint .ui8px/extract crates/ui8kit "$@"
