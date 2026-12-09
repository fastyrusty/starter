#!/usr/bin/env bash
# Export a single-preset project (what BuildY hands to a user): copies the tracked files,
# removes the other presets' code, views, migrations and docs, and makes the chosen
# preset the default. Optionally zips the result.
#
#   scripts/export-preset.sh blog /tmp/my-blog          # directory
#   scripts/export-preset.sh shop /tmp/shop.zip         # zip (needs `zip`)
#   HEADLESS=1 scripts/export-preset.sh blog /tmp/blog  # no admin panel: corporate, blog, shop
#
# HEADLESS=1 makes `headless` a default feature too (no /admin routes, views or handlers; the
# managed API, /media and the tables stay), marks buildy.template.json "mode": "headless" with
# "admin": null, and drops the panel-only HTML snapshots.
set -euo pipefail

PRESET="${1:?usage: scripts/export-preset.sh <crm|kanban|blog|corporate|shop> <out-dir|out.zip>}"
OUT="${2:?usage: scripts/export-preset.sh <preset> <out-dir|out.zip>}"
ALL=(crm kanban blog corporate shop)
[[ " ${ALL[*]} " == *" $PRESET "* ]] || { echo "unknown preset: $PRESET" >&2; exit 2; }
HEADLESS="${HEADLESS:-}"
if [[ -n "$HEADLESS" && ( "$PRESET" == crm || "$PRESET" == kanban ) ]]; then
  echo "$PRESET needs the admin panel (its /app screens sign in through /admin/login): no headless export" >&2
  exit 2
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$(realpath -m "$OUT")"
if [[ "$OUT" == *.zip ]]; then DEST="$(mktemp -d)/site"; else DEST="$OUT"; fi
[[ -e "$DEST" && -n "$(ls -A "$DEST" 2>/dev/null)" ]] && { echo "$DEST is not empty" >&2; exit 2; }
mkdir -p "$DEST"

# Tracked files only: no .git, target/, .env, storage data. Forbidden agent files never ship.
(cd "$ROOT" && git ls-files -z --cached --others --exclude-standard) | (cd "$ROOT" && xargs -0 tar -cf - --) | (cd "$DEST" && tar -xf -)
rm -f "$DEST/.cursor/hooks.json" "$DEST/.cursor/sandbox.json" "$DEST/.cursor/mcp.json"

for other in "${ALL[@]}"; do
  [[ "$other" == "$PRESET" ]] && continue
  rm -rf "$DEST/src/presets/$other.rs" "$DEST/src/presets/$other" "$DEST/docs/presets/$other.md"
  rm -f "$DEST"/database/migrations/*_create_"$other"_tables.rs "$DEST"/tests/snapshots/"$other"_*.snap
  case "$other" in
    corporate|blog|shop) rm -rf "$DEST/resources/views/$other" ;;
  esac
done
if [[ "$PRESET" != crm && "$PRESET" != kanban ]]; then
  rm -rf "$DEST/resources/views/app" "$DEST/src/presets/board.rs"
fi

# The chosen preset becomes the only default feature and the default APP_PRESET.
sed -i.bak -E "s/^default = \[.*\]$/default = [\"$PRESET\"]/" "$DEST/Cargo.toml"
sed -i.bak -E "s/#\[env\(\"APP_PRESET\", default = \"[a-z]+\"\)\]/#[env(\"APP_PRESET\", default = \"$PRESET\")]/" "$DEST/src/config.rs"
sed -i.bak -E "s/^APP_PRESET=.*/APP_PRESET=$PRESET/" "$DEST/.env.example"
sed -i.bak -E "s/^PRESET \?= .*/PRESET ?= $PRESET/" "$DEST/Makefile"
sed -i.bak -E "s/\"preset\": \"[a-z]+\"/\"preset\": \"$PRESET\"/" "$DEST/buildy.template.json"
if [[ -n "$HEADLESS" ]]; then
  sed -i.bak -E "s/^default = \[\"$PRESET\"\]$/default = [\"$PRESET\", \"headless\"]/" "$DEST/Cargo.toml"
  sed -i.bak -E 's/^HEADLESS \?=.*/HEADLESS ?= 1/' "$DEST/Makefile"
  sed -i.bak -E 's/"mode": "full"/"mode": "headless"/; s/^  "admin": \{.*\},$/  "admin": null,/' "$DEST/buildy.template.json"
  rm -rf "$DEST/tests/snapshots"
fi
find "$DEST" -name '*.bak' -delete

if [[ "$OUT" == *.zip ]]; then
  rm -f "$OUT"
  (cd "$(dirname "$DEST")" && zip -qr "$OUT" site)
  echo "exported $PRESET -> $OUT ($(du -h "$OUT" | cut -f1))"
else
  echo "exported $PRESET -> $DEST"
fi
