#!/usr/bin/env bash
# Smoke-test the managed-mode add-on (crates/managed) on PostgreSQL: start a postgres build with
# BUILDY_MANAGED=1 on an empty database, then check the contract API, the tokens and that drafts
# stay hidden from the public. Needs curl, python3 and psql.
#
#   cargo build --features laravel-rust/database-postgres,fasty-admin/postgres
#   DATABASE_URL=postgres://site:site@127.0.0.1:5432/site_blog scripts/managed-smoke.sh blog
#
# HEADLESS=1 (a `headless` build, no admin panel) also checks that /admin… answers 404 while
# the API works.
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
if [[ -n "${HEADLESS:-}" ]]; then
  for path in /admin /admin/login; do check 404 "$path"; done
fi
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
# Writes: create, update, revisions, delete (REST) with a writer token; no secret is printed.
WISSUED="$("$BIN" managed:token-create --name smoke-writer --scopes entries:read,entries:write,revisions:read,media:write,graph:read,types:write,settings:write --days 1 2>>"$LOG" | grep '^{')"
WSECRET="$(python3 -c "import json,sys; print(json.loads(sys.argv[1])['token'])" "$WISSUED")"
if BASE="$BASE" KIND="$KIND" WSECRET="$WSECRET" python3 - <<'PY'
import json, os, sys, urllib.request, urllib.error
base, kind, tok = os.environ["BASE"], os.environ["KIND"], os.environ["WSECRET"]
def call(method, path, body=None, extra=None):
    h = {"Authorization": "Bearer " + tok, "Content-Type": "application/json"}
    h.update(extra or {})
    r = urllib.request.Request(base + "/api/v1" + path, data=None if body is None else json.dumps(body).encode(), method=method, headers=h)
    try:
        with urllib.request.urlopen(r) as res:
            raw = res.read()
            return res.status, (json.loads(raw) if raw else None)
    except urllib.error.HTTPError as e:
        raw = e.read()
        return e.code, (json.loads(raw) if raw else None)
def expect(label, ok):
    print(("ok   " if ok else "FAIL ") + label)
    if not ok:
        sys.exit(1)
c, e = call("POST", "/entries", {"kind": kind, "title": "Smoke write", "content": "hello"}, {"X-Buildy-Source": "agent"})
expect("POST /entries 201 draft v1", c == 201 and e["status"] == "draft" and e["version"] == 1 and e["slug"] == "smoke-write")
eid = e["id"]
c, e = call("PUT", "/entries/" + eid, {"status": "published", "title": "Smoke write 2"})
expect("PUT /entries/{id} v2 published", c == 200 and e["version"] == 2 and e["status"] == "published")
c, _ = call("PUT", "/entries/" + eid, {"status": "weird"})
expect("PUT invalid status 422", c == 422)
c, r = call("GET", "/revisions?entry_id=" + eid)
expect("GET /revisions newest first", c == 200 and r["total"] == 2 and r["data"][0]["version"] == 2 and r["data"][1]["reason"] == "created via agent")
import base64
png = base64.b64encode(bytes.fromhex("89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000a49444154789c63000100000500010d0a2db40000000049454e44ae426082")).decode()
c, m = call("POST", "/media", {"filename": "dot.png", "data": png, "alt": "dot"})
expect("POST /media 201 png", c == 201 and m["mime"] == "image/png" and m["url"].startswith("/media/"))
c, _ = call("POST", "/media", {"filename": "x.txt", "data": base64.b64encode(b"hello").decode()})
expect("POST /media text 415", c == 415)
c, r = call("GET", "/media")
expect("GET /media lists it", c == 200 and r["total"] >= 1)
with urllib.request.urlopen(base + m["url"]) as res:
    expect("the upload is served at /media/<file>", res.status == 200 and res.read(4) == b"\x89PNG")
c, g = call("GET", "/graph")
expect("GET /graph has the entry and a route", c == 200 and any(n["id"] == eid for n in g["nodes"]) and any(n["id"] == "route:/" for n in g["nodes"]) and g["stats"]["nodes"] == len(g["nodes"]))
def rpc(body, auth=True):
    h = {"Content-Type": "application/json", "Accept": "application/json, text/event-stream"}
    if auth:
        h["Authorization"] = "Bearer " + tok
    r = urllib.request.Request(base + "/mcp", data=json.dumps(body).encode(), method="POST", headers=h)
    try:
        with urllib.request.urlopen(r) as res:
            return res.status, json.loads(res.read() or b"null")
    except urllib.error.HTTPError as e:
        return e.code, None
c, _ = rpc({"jsonrpc": "2.0", "id": 1, "method": "ping"}, auth=False)
expect("anonymous /mcp is 401", c == 401)
c, r = rpc({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})
names = [t["name"] for t in r["result"]["tools"]] if c == 200 else []
expect("/mcp tools/list follows the token scopes", "create_entry" in names and "get_graph" in names and "update_menu" not in names)
c, r = rpc({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "create_entry", "arguments": {"entry": {"kind": kind, "title": "Smoke MCP"}}}})
sc = r["result"]["structuredContent"] if c == 200 else {}
expect("/mcp create_entry", c == 200 and "isError" not in r["result"] and sc.get("status") == "draft" and sc.get("version") == 1)
mid = sc.get("id", "")
c, r = rpc({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "list_revisions", "arguments": {"entry_id": mid}}})
expect("/mcp list_revisions via mcp", c == 200 and r["result"]["structuredContent"]["data"][0]["reason"] == "created via mcp")
c, _ = call("DELETE", "/entries/" + mid)
expect("DELETE the MCP entry 204", c == 204)
c, _ = call("DELETE", "/entries/" + eid)
expect("DELETE /entries/{id} 204", c == 204)
c, r = call("GET", "/revisions?entry_id=" + eid)
expect("the delete kept a revision", c == 200 and r["total"] == 3 and r["data"][0]["reason"] == "deleted via api")
first = r["data"][2]["id"]
c, e = call("POST", "/revisions/" + first + "/restore")
expect("POST /revisions/{id}/restore re-creates the entry", c == 201 and e["id"] == eid and e["version"] == 4 and e["title"] == "Smoke write")
c, _ = call("DELETE", "/media/" + m["id"])
expect("DELETE /media/{id} 204", c == 204)
try:
    urllib.request.urlopen(base + m["url"])
    expect("the deleted file is gone", False)
except urllib.error.HTTPError as err:
    expect("the deleted file is gone", err.code == 404)
c, t = call("POST", "/content-types", {"name": "Smoke types", "slug": "smoke-types", "fields": [{"name": "title", "type": "text", "required": True}, {"name": "level", "type": "select", "options": ["low", "high"]}]})
expect("POST /content-types 201", c == 201 and t["slug"] == "smoke-types" and len(t["fields"]) == 2)
c, e = call("POST", "/entries", {"kind": "smoke-types", "title": "Typed", "status": "published", "metadata": {"field:level": "high"}})
expect("a runtime-type entry 201", c == 201 and e["kind"] == "smoke-types" and e["metadata"]["field:level"]["value"] == "high")
c, _ = call("POST", "/entries", {"kind": "smoke-types", "title": "Bad", "metadata": {"field:level": "max"}})
expect("a bad option is 422", c == 422)
c, _ = call("DELETE", "/content-types/smoke-types")
expect("DELETE /content-types/{id} 204", c == 204)
c, s = call("PUT", "/settings/smoke_key", {"value": "on"})
expect("PUT /settings/{key}", c == 200 and s["key"] == "smoke_key" and s["value"] == "on")
c, _ = call("PUT", "/settings/title", {"value": "x"})
expect("PUT /settings/title is 422", c == 422)
PY
then :; else FAILED=1; fi
"$BIN" managed:token-revoke "$TOKEN_ID" >/dev/null 2>>"$LOG" && echo "ok   managed:token-revoke" || { echo "FAIL managed:token-revoke"; FAILED=1; }
check 401 /api/v1/entries "" "$SECRET"

[[ "$FAILED" == 0 ]] && echo "managed-smoke $PRESET: OK" || { echo "managed-smoke $PRESET: FAILED"; exit 1; }
