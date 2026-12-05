#!/usr/bin/env bash
# The ui8px gate (ui8kit preset, max 0). Block layer: the kit macros (crates/ui/views, mirrored into
# .ui8px/extract by scripts/ui8px-extract.py), the /ui8kit page and the generated kit crate. App
# layer: every view (resources/views, crates/admin/views, crates/ui/views). The policy is
# .ui8px/policy (extends ui8kit; allowed.json lists the app-level deltas and says why).
#
# ui8px 0.5.0 is built from github.com/ui8kit/ui8px-cli at a pinned commit (tag v0.5.0 =
# 7e5eb9a65a9eacbbaab34778bc19dfd091e373c3; no npm registry package needed). The build fails if the
# fetched tree is not that commit. Set UI8PX="node /path/to/dist/index.js" to use another build.
set -euo pipefail
TAG="${UI8PX_TAG:-v0.5.0}"
SHA="${UI8PX_SHA:-7e5eb9a65a9eacbbaab34778bc19dfd091e373c3}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
if [[ -z "${UI8PX:-}" ]]; then
  DIR="target/tools/ui8px-cli-${SHA:0:7}"
  if [[ ! -f "$DIR/dist/index.js" ]]; then
    rm -rf "$DIR"
    git -c advice.detachedHead=false clone -q --depth 1 --branch "$TAG" https://github.com/ui8kit/ui8px-cli "$DIR"
    got="$(git -C "$DIR" rev-parse HEAD)"
    if [[ "$got" != "$SHA" ]]; then
      echo "ui8px $TAG is $got, expected $SHA: refusing to build" >&2
      rm -rf "$DIR"; exit 1
    fi
    (cd "$DIR" && npm ci --silent --no-audit --no-fund && npm run --silent build)
  fi
  UI8PX="node $DIR/dist/index.js"
fi
python3 scripts/ui8px-extract.py
$UI8PX lint .ui8px/extract crates/ui8kit "$@"
$UI8PX lint resources/views crates/admin/views crates/ui/views "$@"
