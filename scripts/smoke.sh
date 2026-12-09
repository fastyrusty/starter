#!/usr/bin/env bash
# Smoke-test one preset end to end with curl: start the binary on a fresh data dir, wait for
# /healthz, fetch the public pages and /ui8kit, sign in to /admin, create a record, and use a public form.
# A headless build (HEADLESS=1, or "mode": "headless" in buildy.template.json) checks instead that
# /admin… answers 404, the header has no Admin button and the public forms still work.
#
#   scripts/smoke.sh corporate            # uses target/debug/site
#   BIN=target/release/site scripts/smoke.sh shop 18805
#   HEADLESS=1 BIN=target/debug/site scripts/smoke.sh blog
set -euo pipefail

PRESET="${1:?usage: scripts/smoke.sh <crm|kanban|blog|corporate|shop> [port]}"
PORT="${2:-18700}"
BIN="${BIN:-target/debug/site}"
BASE="http://localhost:${PORT}"
DATA="$(mktemp -d)"
JAR="${DATA}/cookies.txt"
LOG="${DATA}/server.log"
FAILED=0
HEADLESS="${HEADLESS:-}"
if [[ -z "$HEADLESS" ]] && grep -q '"mode": "headless"' "$(dirname "$0")/../buildy.template.json" 2>/dev/null; then HEADLESS=1; fi
if [[ -n "$HEADLESS" && ( "$PRESET" == crm || "$PRESET" == kanban ) ]]; then echo "$PRESET has no headless build" >&2; exit 2; fi

cleanup() {
  [[ -n "${PID:-}" ]] && kill "$PID" 2>/dev/null || true
  if [[ "$FAILED" != 0 ]]; then echo "--- server log ($LOG)"; tail -n 40 "$LOG"; else rm -rf "$DATA"; fi
}
trap cleanup EXIT

"$BIN" --preset "$PRESET" --port "$PORT" --data-dir "$DATA" >"$LOG" 2>&1 &
PID=$!
for _ in $(seq 1 100); do
  curl -fsS "$BASE/healthz" >/dev/null 2>&1 && break
  sleep 0.2
done

check() { # check <expected-status> <path> [needle]
  local code body
  body="$(curl -sS -b "$JAR" -c "$JAR" -o "$DATA/body" -w '%{http_code}' "$BASE$2")" || true
  code="$body"
  if [[ "$code" != "$1" ]]; then echo "FAIL $2 -> $code (want $1)"; FAILED=1; return; fi
  if [[ -n "${3:-}" ]] && ! grep -q -- "$3" "$DATA/body"; then echo "FAIL $2 missing '$3'"; FAILED=1; return; fi
  echo "ok   $code $2"
}

token() { curl -sS -b "$JAR" -c "$JAR" "$BASE$1" | grep -o 'name="_token" value="[^"]*"' | head -n1 | sed 's/.*value="//;s/"$//'; }

post() { # post <path> <expected-redirect-substring> key=value...
  local path="$1" want="$2" referer="${REFERER:-$BASE$1}"; shift 2
  local args=() kv
  for kv in "$@"; do args+=(--data-urlencode "$kv"); done
  local out
  out="$(curl -sS -b "$JAR" -c "$JAR" -o /dev/null -w '%{http_code} %{redirect_url}' -H "Referer: $referer" --data-urlencode "_token=$TOKEN" "${args[@]}" "$BASE$path")"
  if [[ "$out" != 302*"$want"* ]]; then echo "FAIL POST $path -> $out (want redirect to *$want*)"; FAILED=1; return; fi
  echo "ok   POST $path -> ${out#* }"
}

check 200 /healthz
check 200 /ui8kit 'data-ui8kit="theme-toggle"'
case "$PRESET" in
  corporate) PAGES=(/ /services /services/web-design /cases /cases/northwind-relaunch /team /contact /p/about) ;;
  blog) PAGES=(/ /posts/one-binary /categories /categories/engineering /tags/rust) ;;
  shop) PAGES=(/ /?category=apparel /products/sticker-pack /cart) ;;
  crm) PAGES=(/) ;;
  kanban) PAGES=(/) ;;
esac
for page in "${PAGES[@]}"; do check 200 "$page"; done
check 404 /definitely-missing

if [[ -n "$HEADLESS" ]]; then
  # No panel: every /admin path is 404 and the public header has no link to it.
  for path in /admin /admin/ /admin/login /admin/r/settings /admin/types /admin/media; do check 404 "$path"; done
  check 200 / 'data-ui8kit="theme-toggle"'
  if grep -q 'href="/admin' "$DATA/body"; then echo "FAIL / links to the panel"; FAILED=1; else echo "ok   no Admin button"; fi
  # The contract API needs BUILDY_MANAGED=1 on PostgreSQL (scripts/managed-smoke.sh): not here.
  check 404 /api/v1/manifest
  case "$PRESET" in
    corporate)
      TOKEN="$(token /contact)"
      post /contact "/contact" name="Smoke Test" email=smoke@example.com message="Please call me back about a site."
      ;;
    blog)
      TOKEN="$(token /posts/one-binary)"
      post /posts/one-binary/comments "/posts/one-binary" author_name="Tester" body="Nice post"
      ;;
    shop)
      check 200 /products/sticker-pack
      PRODUCT="$(grep -o 'name="product_id" value="[^"]*"' "$DATA/body" | head -n1 | sed 's/.*value="//;s/"$//')"
      TOKEN="$(token /products/sticker-pack)"
      post /cart/add "/cart" product_id="$PRODUCT" quantity=1
      TOKEN="$(token /checkout)"
      post /checkout "/orders/FR-" customer_name="Smoke Buyer" email=buyer@example.com address="1 Test street"
      ;;
  esac
  if [[ "$FAILED" != 0 ]]; then echo "SMOKE FAILED: $PRESET (headless)"; exit 1; fi
  echo "SMOKE OK: $PRESET (headless)"
  exit 0
fi

# Admin: guests are redirected, then sign in.
check 302 /admin
TOKEN="$(token /admin/login)"
# Without APP_ENV the binary runs as production, so the first admin gets a generated password
# in $DATA/initial-admin-password (the default `password` never works there).
ADMIN_PASSWORD_USED="password"
if [[ -f "$DATA/initial-admin-password" ]]; then
  ADMIN_PASSWORD_USED="$(sed -n 2p "$DATA/initial-admin-password")"
  post /admin/login "/admin/login" email=admin@example.com password=password
  TOKEN="$(token /admin/login)"
fi
post /admin/login "/admin" email=admin@example.com password="$ADMIN_PASSWORD_USED"
check 200 /admin/ "Dashboard"
# The markdown editor's Preview tab: JSON POST with the CSRF header, sanitized HTML back.
TOKEN="$(token /admin/)"
PREVIEW="$(curl -sS -b "$JAR" -c "$JAR" -H "X-CSRF-TOKEN: $TOKEN" -H "Content-Type: application/json" -H "Accept: application/json" \
  --data '{"markdown":"**smoke** [x](javascript:alert(1))"}' "$BASE/admin/markdown/preview")"
if [[ "$PREVIEW" == *"<strong>smoke</strong>"* && "$PREVIEW" != *"javascript:"* ]]; then echo "ok   POST /admin/markdown/preview"; else echo "FAIL POST /admin/markdown/preview -> $PREVIEW"; FAILED=1; fi

case "$PRESET" in
  corporate)
    TOKEN="$(token /admin/r/services/create)"
    REFERER="$BASE/admin/r/services/create" post /admin/r/services "/edit" title="Hosting & care" summary="We keep it running" price_from_cents="1,250.50" position=5 status=published icon=shield body_md="## Care"
    check 200 /services/hosting-care "\$1,250.50"
    TOKEN="$(token /contact)"
    post /contact "/contact" name="Smoke Test" email=smoke@example.com message="Please call me back about a site."
    check 200 "/admin/r/leads?q=Smoke" "smoke@example.com"
    ;;
  blog)
    TOKEN="$(token /admin/r/posts/create)"
    REFERER="$BASE/admin/r/posts/create" post /admin/r/posts "/edit" title="Smoke post" status=published body_md="Hello **smoke**" published_at="2026-12-01T10:00"
    check 200 /posts/smoke-post "<strong>smoke</strong>"
    TOKEN="$(token /posts/smoke-post)"
    post /posts/smoke-post/comments "/posts/smoke-post" author_name="Tester" body="Nice post"
    check 200 "/admin/r/comments?filter%5Bstatus%5D=pending" "Nice post"
    ;;
  shop)
    TOKEN="$(token /admin/r/products/create)"
    REFERER="$BASE/admin/r/products/create" post /admin/r/products "/edit" name="Smoke mug" price_cents="12.00" currency=USD stock=5 status=active attributes_json='{"color":"white"}'
    check 200 /products/smoke-mug "\$12.00"
    PRODUCT="$(grep -o 'name="product_id" value="[^"]*"' "$DATA/body" | head -n1 | sed 's/.*value="//;s/"$//')"
    TOKEN="$(token /products/smoke-mug)"
    post /cart/add "/cart" product_id="$PRODUCT" quantity=2
    check 200 /cart "\$24.00"
    TOKEN="$(token /checkout)"
    post /checkout "/orders/FR-" customer_name="Smoke Buyer" email=buyer@example.com address="1 Test street"
    check 200 "/admin/r/orders?q=Smoke" "Smoke Buyer"
    ;;
  crm)
    check 200 /app "Deals pipeline"
    TOKEN="$(token /admin/r/deals/create)"
    REFERER="$BASE/admin/r/deals/create" post /admin/r/deals "/edit" title="Smoke deal" amount_cents="5,000" currency=USD stage=lead
    check 200 /app "Smoke deal"
    DEAL="$(grep -o 'data-id="[^"]*"' "$DATA/body" | head -n1 | sed 's/data-id="//;s/"$//')"
    CSRF="$(grep -o 'name="csrf-token" content="[^"]*"' "$DATA/body" | sed 's/.*content="//;s/"$//')"
    out="$(curl -sS -b "$JAR" -c "$JAR" -H 'Content-Type: application/json' -H 'Accept: application/json' -H "X-CSRF-TOKEN: $CSRF" -d "{\"task\":\"$DEAL\",\"column\":\"won\",\"position\":0}" "$BASE/app/deals/move")"
    [[ "$out" == *'"ok":true'* ]] && echo "ok   POST /app/deals/move -> $out" || { echo "FAIL move -> $out"; FAILED=1; }
    ;;
  kanban)
    check 200 /app "Product launch"
    check 200 /app/boards/product-launch "SQLite backups"
    TOKEN="$(token /app/boards/product-launch)"
    COLUMN="$(grep -o 'data-column="[^"]*"' "$DATA/body" | head -n1 | sed 's/data-column="//;s/"$//')"
    post /app/boards/product-launch/tasks "/app/boards/product-launch" column_id="$COLUMN" title="Smoke card"
    check 200 /app/boards/product-launch "Smoke card"
    TASK="$(grep -o 'data-id="[^"]*"' "$DATA/body" | tail -n1 | sed 's/data-id="//;s/"$//')"
    LAST="$(grep -o 'data-column="[^"]*"' "$DATA/body" | tail -n1 | sed 's/data-column="//;s/"$//')"
    CSRF="$(grep -o 'name="csrf-token" content="[^"]*"' "$DATA/body" | sed 's/.*content="//;s/"$//')"
    out="$(curl -sS -b "$JAR" -c "$JAR" -H 'Content-Type: application/json' -H 'Accept: application/json' -H "X-CSRF-TOKEN: $CSRF" -d "{\"task\":\"$TASK\",\"column\":\"$LAST\",\"position\":0}" "$BASE/app/tasks/move")"
    [[ "$out" == *'"ok":true'* ]] && echo "ok   POST /app/tasks/move -> $out" || { echo "FAIL move -> $out"; FAILED=1; }
    TOKEN="$(token /admin/r/tasks/create)"
    BOARD="$(curl -sS -b "$JAR" "$BASE/admin/r/tasks/create" | grep -o '<option value="[0-9A-Z]\{26\}"' | head -n1 | sed 's/<option value="//;s/"$//')"
    REFERER="$BASE/admin/r/tasks/create" post /admin/r/tasks "/edit" title="Admin task" board_id="$BOARD" column_id="$COLUMN" priority=high
    ;;
esac

# Every admin resource index renders.
for slug in $(curl -sS -b "$JAR" "$BASE/admin/" | grep -o 'href="/admin/r/[a-z_-]*"' | sort -u | sed 's#href="/admin/r/##;s/"$//'); do
  check 200 "/admin/r/$slug"
  want=200; [[ "$slug" == order-items ]] && want=403 # read-only resource
  check "$want" "/admin/r/$slug/create"
done
check 200 /admin/types
check 200 /admin/media

if [[ "$FAILED" != 0 ]]; then echo "SMOKE FAILED: $PRESET"; exit 1; fi
echo "SMOKE OK: $PRESET"
