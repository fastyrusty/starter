#!/usr/bin/env bash
# Vendor the ui8kit/contract files the managed API serves and checks against: openapi.json and
# mcp-tools.json (served at /api/v1/openapi.json and /api/v1/mcp-tools.json) and the JSON
# Schemas of the records (scripts/contract-check.py). Pinned by commit; run it to move the pin.
#
#   scripts/contract-sync.sh <commit>      # e.g. 1d1ee48 (a full or short ui8kit/contract commit)
#
# The same file in fastyrusty/starter and fastygo/laravel-starter; the folder is
# crates/managed/contract (Rust) or internal/managed/contract (Go).
set -euo pipefail

REF="${1:?usage: scripts/contract-sync.sh <ui8kit/contract commit>}"
DIR="${CONTRACT_DIR:-$([[ -d crates/managed ]] && echo crates/managed/contract || echo internal/managed/contract)}"
FILES=(openapi.json mcp-tools.json mcp-tools.schema.json manifest.schema.json entry.schema.json term.schema.json
  taxonomy.schema.json comment.schema.json menu.schema.json settings.schema.json dictionary.schema.json revision.schema.json
  media.schema.json content-type.schema.json user.schema.json role.schema.json api-token.schema.json order.schema.json
  payment.schema.json refund.schema.json entitlement.schema.json)

SHA="$(curl -fsSL "https://api.github.com/repos/ui8kit/contract/commits/$REF" | python3 -c 'import json,sys; print(json.load(sys.stdin)["sha"])')"
VERSION="$(curl -fsSL "https://raw.githubusercontent.com/ui8kit/contract/$SHA/package.json" | python3 -c 'import json,sys; print(json.load(sys.stdin)["version"])')"
mkdir -p "$DIR"
for f in "${FILES[@]}"; do
  curl -fsSL "https://raw.githubusercontent.com/ui8kit/contract/$SHA/public/$f" -o "$DIR/$f"
done
cat > "$DIR/README.md" <<MD
# Vendored ui8kit/contract files

From [ui8kit/contract](https://github.com/ui8kit/contract) \`public/\` at commit \`$SHA\`
(package $VERSION, Codex v0.4.0, profile managed/v1). Do not edit: run
\`scripts/contract-sync.sh <commit>\` to move the pin.

- \`openapi.json\`, \`mcp-tools.json\`: embedded in the binary, served at \`/api/v1/openapi.json\`
  (servers \`/api/v1\`, the order routes only on a commerce site) and \`/api/v1/mcp-tools.json\`
  (the tools the site's \`POST /mcp\` implements, without the \`proposed\` part).
- \`*.schema.json\`: read by \`scripts/contract-check.py\`, which validates the real answers of a
  running managed site against them (CI job \`postgres\`).
MD
echo "contract: $DIR at ui8kit/contract $SHA ($VERSION)"
