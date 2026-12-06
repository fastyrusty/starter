#!/usr/bin/env bash
# Smoke-test the managed-mode add-on (crates/managed) on PostgreSQL: start a postgres build with
# BUILDY_MANAGED=1 on an empty database, then check the contract API, the tokens and that drafts
# stay hidden from the public. Needs curl, python3 and psql.
#
#   cargo build --features laravel-rust/database-postgres,fasty-admin/postgres
#   DATABASE_URL=postgres://site:site@127.0.0.1:5432/site_blog scripts/managed-smoke.sh blog
set -euo pipefail

PRESET="${1:?usage: DATABASE_URL=postgres://... scripts/managed-smoke.sh <blog|corporate> [port]}"
PORT="${2:-18760}"
BIN="${BIN:-target/debug/site}"
BASE="http://127.0.0.1:${PORT}"
DATA="$(mktemp -d)"
LOG="${DATA}/server.log"
FAILED=0
: "${DATABASE_URL:?DATABASE_URL must point at an empty PostgreSQL database}"
export DATABASE_URL DB_CONNECTION=postgres BUILDY_MANAGED=1 APP_PRESET="$PRESET" APP_DATA_DIR="$DATA"

cleanup() {
  [[ -n "${PID:-}" ]] && kill "$PID" 2>/dev/null || true
  if [[ "$FAILED" != 0 ]]; then echo "--- server log ($LOG)"; tail -n 40 "$LOG"; else rm -rf "$DATA"; fi
}
trap cleanup EXIT

"$BIN" dev --port "$PORT" >"$LOG" 2>&1 &
PID=$!
for _ in $(seq 1 150); do
  curl -fsS "$BASE/healthz" >/dev/null 2>&1 && break
  sleep 0.2
done

# check <expected-status> <path> [python expression on the JSON body `j`] [token]
check() {
  local code auth=()
  [[ -n "${4:-}" ]] && auth=(-H "Authorization: Bearer $4")
  code="$(curl -sS -o "$DATA/body" -w '%{http_code}' "${auth[@]}" "$BASE$2")" || true
  if [[ "$code" != "$1" ]]; then echo "FAIL $2 -> $code (want $1)"; FAILED=1; return; fi
  if [[ -n "${3:-}" ]] && ! python3 -c "import json,sys; j=json.load(open('$DATA/body')); sys.exit(0 if ($3) else 1)"; then
    echo "FAIL $2: not ($3)"; FAILED=1; return
  fi
  echo "ok   $code $2"
}

check 200 /healthz
check 200 /api/v1/manifest "j['resources']"
check 200 /api/v1/settings "j['id']=='site' and j['locale']=='en'"
check 200 /api/v1/openapi.json "'/entries' in j['paths']"
check 200 /api/v1/menus "j['data'][0]['id']=='primary'"
check 200 /api/v1/dictionary "j['locale']=='en'"
check 404 /api/v1/menus/nope
check 401 /api/v1/entries "j['error']=='unauthorized'" "bty_nope"
check 401 /api/v1/tokens

case "$PRESET" in
  blog)
    KIND=post TABLE=posts
    check 200 /api/v1/taxonomies "[t['definition']['id'] for t in j['data']]==['category','tag']"
    check 200 "/api/v1/terms?taxonomy=tag" "j['total']>0 and j['data'][0]['taxonomy_id']=='tag'"
    check 200 /api/v1/comments "all(c['status']=='approved' for c in j['data'])"
    ;;
  corporate)
    KIND=page TABLE=pages
    check 200 "/api/v1/entries?kind=service" "j['total']>0"
    check 200 /api/v1/menus/primary "len(j['items'])>0"
    ;;
  *) echo "managed-smoke covers blog and corporate"; exit 2 ;;
esac

check 200 "/api/v1/entries?kind=$KIND" "j['total']>0 and all(e['status']=='published' and e['locale']=='en' and e['version']>=1 for e in j['data'])"
FIRST="$(python3 -c "import json; print(json.load(open('$DATA/body'))['data'][0]['id'])")"
check 200 "/api/v1/entries/$FIRST" "j['id']=='$FIRST' and j['format']=='markdown' and 'content' in j"

# A draft: hidden from the public, visible with entries:read.
psql "$DATABASE_URL" -qAtc "INSERT INTO $TABLE (id, title, slug, status, created_at, updated_at) VALUES ('01SMOKEDRAFT00000000000000', 'Smoke draft', 'smoke-draft', 'draft', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')"
check 404 /api/v1/entries/01SMOKEDRAFT00000000000000
check 200 "/api/v1/entries?status=draft" "j['total']==0"

ISSUED="$("$BIN" managed:token-create --name smoke --scopes entries:read,tokens:write --days 1 2>>"$LOG" | grep '^{')"
SECRET="$(python3 -c "import json,sys; print(json.loads(sys.argv[1])['token'])" "$ISSUED")"
TOKEN_ID="$(python3 -c "import json,sys; print(json.loads(sys.argv[1])['record']['id'])" "$ISSUED")"
[[ "$SECRET" == bty_* ]] && echo "ok   managed:token-create" || { echo "FAIL managed:token-create"; FAILED=1; }
check 200 /api/v1/entries/01SMOKEDRAFT00000000000000 "j['status']=='draft'" "$SECRET"
check 200 "/api/v1/entries?status=draft" "j['total']==1" "$SECRET"
check 200 /api/v1/tokens "j['data'][0]['name']=='smoke' and 'token_hash' not in j['data'][0]" "$SECRET"
if psql "$DATABASE_URL" -qAtc "SELECT count(*) FROM api_tokens WHERE token_hash = '$SECRET'" | grep -qx 0; then
  echo "ok   the secret is not stored"
else
  echo "FAIL the secret is stored"; FAILED=1
fi
"$BIN" managed:token-list 2>>"$LOG" | grep -q '"smoke"' && echo "ok   managed:token-list" || { echo "FAIL managed:token-list"; FAILED=1; }
"$BIN" managed:token-revoke "$TOKEN_ID" >/dev/null 2>>"$LOG" && echo "ok   managed:token-revoke" || { echo "FAIL managed:token-revoke"; FAILED=1; }
check 401 /api/v1/entries "" "$SECRET"

[[ "$FAILED" == 0 ]] && echo "managed-smoke $PRESET: OK" || { echo "managed-smoke $PRESET: FAILED"; exit 1; }
