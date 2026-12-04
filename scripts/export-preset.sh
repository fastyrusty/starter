#!/usr/bin/env bash
# Export a single-preset project (what BuildY hands to a user): copies the tracked files,
# removes the other presets' code, views, SQL, migrations and docs, and makes the chosen
# preset the default. Optionally zips the result.
#
#   scripts/export-preset.sh blog /tmp/my-blog          # directory
#   scripts/export-preset.sh shop /tmp/shop.zip         # zip (needs `zip`)
set -euo pipefail

PRESET="${1:?usage: scripts/export-preset.sh <crm|kanban|blog|corporate|shop> <out-dir|out.zip>}"
OUT="${2:?usage: scripts/export-preset.sh <preset> <out-dir|out.zip>}"
ALL=(crm kanban blog corporate shop)
[[ " ${ALL[*]} " == *" $PRESET "* ]] || { echo "unknown preset: $PRESET" >&2; exit 2; }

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
  rm -rf "$DEST/src/presets/$other.rs" "$DEST/src/presets/$other" "$DEST/database/sql/$other.sql" "$DEST/docs/presets/$other.md"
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
find "$DEST" -name '*.bak' -delete

if [[ "$OUT" == *.zip ]]; then
  rm -f "$OUT"
  (cd "$(dirname "$DEST")" && zip -qr "$OUT" site)
  echo "exported $PRESET -> $OUT ($(du -h "$OUT" | cut -f1))"
else
  echo "exported $PRESET -> $DEST"
fi
