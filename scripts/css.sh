#!/usr/bin/env bash
# Build the kit stylesheet: crates/ui/styles/index.css -> crates/ui/assets/ui8kit.css with the
# standalone Tailwind v4 CLI (no Node). The output is committed and embedded in the binary, so
# `cargo build` never needs Tailwind; rerun this after changing classes in any view or the kit.
#
#   scripts/css.sh           # build (downloads the pinned CLI into target/tools on first use)
#   scripts/css.sh --check   # fail if the committed CSS is stale (CI)
#
# The downloaded CLI is checked against the official SHA256 of its release asset (pinned below,
# from the release's sha256sums.txt). Another TAILWIND_VERSION needs TAILWIND_SHA256 as well;
# TAILWIND=/path/to/tailwindcss uses your own binary and skips the download and the check.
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
# Official checksums of v4.3.5 (https://github.com/tailwindlabs/tailwindcss/releases/tag/v4.3.5).
pinned() {
  case "$VERSION-$1" in
    4.3.5-tailwindcss-linux-x64) echo e47695cee3f0d90623a91f3939b08bdee610eb5ad99340adff9d4145b284d6cc ;;
    4.3.5-tailwindcss-linux-arm64) echo ffcd0d21dbd7c605dc12743ff0c0b47debc963c86b399674084c1c8f2c96ecad ;;
    4.3.5-tailwindcss-macos-arm64) echo f3f4f5d1727e2b693b8f1c9a1492b5dd87008c86ea286bee1589cb458e6235fc ;;
    4.3.5-tailwindcss-macos-x64) echo a63702686a3ed048b3135d84a73be49ea9d47f880c9b20e54b3ef60934ad8cdf ;;
    4.3.5-tailwindcss-windows-x64.exe) echo 2803583268c53f4713e89943e211081fddb186c0a4a7d07b5c342c6ae853ec95 ;;
  esac
}
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
if [[ -n "${TAILWIND:-}" ]]; then
  BIN="$TAILWIND"
else
  BIN="target/tools/tailwindcss-$VERSION"
  WANT="${TAILWIND_SHA256:-$(pinned "$asset")}"
  [[ -n "$WANT" ]] || { echo "no pinned SHA256 for $asset v$VERSION: set TAILWIND_SHA256" >&2; exit 1; }
  if [[ ! -x "$BIN" ]]; then
    mkdir -p "$(dirname "$BIN")"
    curl -fsSL "https://github.com/tailwindlabs/tailwindcss/releases/download/v$VERSION/$asset" -o "$BIN.part"
    chmod +x "$BIN.part"
    mv "$BIN.part" "$BIN"
  fi
  GOT="$(sha256 "$BIN")"
  if [[ "$GOT" != "$WANT" ]]; then
    rm -f "$BIN"
    echo "$asset v$VERSION: SHA256 $GOT does not match the pinned $WANT (deleted; rerun)" >&2
    exit 1
  fi
fi
OUT=crates/ui/assets/ui8kit.css
if [[ "${1:-}" == "--check" ]]; then
  tmp="$(mktemp)"
  trap 'rm -f "$tmp"' EXIT
  "$BIN" -i crates/ui/styles/index.css -o "$tmp" --minify 2>/dev/null
  if ! cmp -s "$tmp" "$OUT"; then
    echo "$OUT is stale: run scripts/css.sh and commit the result" >&2
    exit 1
  fi
  echo "css: $OUT is up to date (tailwindcss $VERSION)"
else
  "$BIN" -i crates/ui/styles/index.css -o "$OUT" --minify
  echo "css: $OUT $(wc -c < "$OUT") bytes"
fi
