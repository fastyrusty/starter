#!/usr/bin/env bash
# Build the kit stylesheet: crates/ui/styles/index.css -> crates/ui/assets/ui8kit.css with the
# standalone Tailwind v4 CLI (no Node). The output is committed and embedded in the binary, so
# `cargo build` never needs Tailwind; rerun this after changing classes in any view or the kit.
#
#   scripts/css.sh           # build (downloads the pinned CLI into target/tools on first use)
#   scripts/css.sh --check   # fail if the committed CSS is stale (CI)
set -euo pipefail
VERSION="${TAILWIND_VERSION:-4.3.5}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) asset=tailwindcss-linux-x64 ;;
  Linux-aarch64) asset=tailwindcss-linux-arm64 ;;
  Darwin-arm64) asset=tailwindcss-macos-arm64 ;;
  Darwin-x86_64) asset=tailwindcss-macos-x64 ;;
  *) asset=tailwindcss-windows-x64.exe ;;
esac
BIN="${TAILWIND:-target/tools/tailwindcss-$VERSION}"
if [[ ! -x "$BIN" ]]; then
  mkdir -p "$(dirname "$BIN")"
  curl -fsSL "https://github.com/tailwindlabs/tailwindcss/releases/download/v$VERSION/$asset" -o "$BIN"
  chmod +x "$BIN"
fi
OUT=crates/ui/assets/ui8kit.css
if [[ "${1:-}" == "--check" ]]; then
  tmp="$(mktemp)"
  "$BIN" -i crates/ui/styles/index.css -o "$tmp" --minify 2>/dev/null
  if ! cmp -s "$tmp" "$OUT"; then
    echo "$OUT is stale: run scripts/css.sh and commit the result" >&2
    exit 1
  fi
  echo "css: $OUT is up to date"
else
  "$BIN" -i crates/ui/styles/index.css -o "$OUT" --minify
  echo "css: $OUT $(wc -c < "$OUT") bytes"
fi
