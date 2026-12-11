#!/usr/bin/env bash
# Start a managed build on an empty PostgreSQL database and check its real /api/v1 answers against
# the vendored ui8kit/contract schemas (scripts/contract-check.py, JSON Schema 2020-12).
#
#   python3 -m venv /tmp/cc && /tmp/cc/bin/pip install jsonschema==4.26.0
#   DATABASE_URL=postgres://site:site@127.0.0.1:5432/contract_blog PYTHON=/tmp/cc/bin/python scripts/contract-check.sh blog
#
# BIN is the managed build (default target/debug/site, else ./site). The same file in
# fastyrusty/starter and fastygo/laravel-starter.
set -euo pipefail

PRESET="${1:?usage: DATABASE_URL=postgres://... scripts/contract-check.sh <blog|corporate> [port]}"
PORT="${2:-18790}"
BIN="${BIN:-$([[ -x target/debug/site ]] && echo target/debug/site || echo ./site)}"
PYTHON="${PYTHON:-python3}"
CONTRACT_DIR="${CONTRACT_DIR:-$([[ -d crates/managed/contract ]] && echo crates/managed/contract || echo internal/managed/contract)}"
DATA="$(mktemp -d)"
LOG="${DATA}/server.log"
: "${DATABASE_URL:?DATABASE_URL must point at an empty PostgreSQL database}"
export DATABASE_URL DB_CONNECTION=postgres BUILDY_MANAGED=1 APP_PRESET="$PRESET" APP_DATA_DIR="$DATA"

cleanup() {
  local rc=$?
  [[ -n "${PID:-}" ]] && kill "$PID" 2>/dev/null || true
  if [[ "$rc" != 0 ]]; then echo "--- server log ($LOG)"; tail -n 40 "$LOG"; else rm -rf "$DATA"; fi
}
trap cleanup EXIT

"$BIN" dev --port "$PORT" >"$LOG" 2>&1 &
PID=$!
for _ in $(seq 1 150); do
  curl -fsS "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1 && break
  sleep 0.2
done

# A commerce build (EXTRA_SCOPES has orders:read): one paid order with lines, payment, refund and
# entitlement (scripts/contract-commerce.sql), so GET /orders and /orders/{id} have a record to check.
if [[ ",${EXTRA_SCOPES:-}," == *,orders:read,* ]]; then
  psql "$DATABASE_URL" -q -v ON_ERROR_STOP=1 -f scripts/contract-commerce.sql >>"$LOG" 2>&1
fi

SCOPES=entries:read,entries:write,terms:read,terms:write,comments:read,comments:write,menus:read,menus:write
SCOPES+=,settings:read,settings:write,media:write,graph:read,revisions:read,types:read,types:write,users:read,tokens:write
SCOPES+="${EXTRA_SCOPES:+,$EXTRA_SCOPES}"
TOKEN="$("$BIN" managed:token-create --name contract-check --scopes "$SCOPES" --days 1 2>>"$LOG" | grep '^{' |
  "$PYTHON" -c 'import json,sys; print(json.load(sys.stdin)["token"])')"
BASE="http://127.0.0.1:$PORT" TOKEN="$TOKEN" "$PYTHON" scripts/contract-check.py "$PRESET" "$CONTRACT_DIR"
