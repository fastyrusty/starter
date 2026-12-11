#!/usr/bin/env python3
"""Check real managed-API answers against the ui8kit/contract schemas (JSON Schema 2020-12).

Every answer is validated against the response schema the contract's openapi.json declares for
that route and status; the record schemas (entry, media, content-type, api-token, ...) are the
vendored copies in the contract folder, never fetched. Also checks that the site's own
/api/v1/openapi.json and /api/v1/mcp-tools.json stay inside the contract.

    BASE=http://127.0.0.1:18760 TOKEN=bty_... scripts/contract-check.py <blog|corporate|shop> [contract dir]

TOKEN needs every scope (`managed:token-create --scopes` with all of them; contract-check.sh adds
$EXTRA_SCOPES, e.g. orders:read on a commerce build). Needs
`pip install jsonschema==4.26.0`. The same file in fastyrusty/starter and fastygo/laravel-starter.
"""
import base64
import json
import os
import re
import sys
import urllib.error
import urllib.request
from pathlib import Path

from jsonschema import Draft202012Validator, FormatChecker
from referencing import Registry, Resource
from referencing.jsonschema import DRAFT202012

PRESET = sys.argv[1] if len(sys.argv) > 1 else "blog"
DIR = Path(sys.argv[2] if len(sys.argv) > 2 else os.environ.get("CONTRACT_DIR", "")).resolve()
BASE, TOKEN = os.environ["BASE"].rstrip("/"), os.environ["TOKEN"]
OPENAPI_URI = "https://schema.buildy.tw/openapi.json"

openapi = json.loads((DIR / "openapi.json").read_text())
tools_doc = json.loads((DIR / "mcp-tools.json").read_text())
registry = Registry()
for f in sorted(DIR.glob("*.schema.json")):
    doc = json.loads(f.read_text())
    registry = registry.with_resource(doc["$id"], Resource(contents=doc, specification=DRAFT202012))
registry = registry.with_resource(OPENAPI_URI, Resource(contents=openapi, specification=DRAFT202012))

formats = FormatChecker()
RFC3339 = re.compile(r"^\d{4}-\d{2}-\d{2}[Tt]\d{2}:\d{2}:\d{2}(\.\d+)?([Zz]|[+-]\d{2}:\d{2})$")


@formats.checks("date-time")
def _date_time(value):
    return not isinstance(value, str) or bool(RFC3339.match(value))


FAILED = []


def say(ok, label, why=""):
    print(("ok   " if ok else "FAIL ") + label + ("" if ok else f": {why}"))
    if not ok:
        FAILED.append(label)


def call(method, path, body=None, token=True):
    h = {"Accept": "application/json"}
    if token:
        h["Authorization"] = "Bearer " + TOKEN
    data = None
    if body is not None:
        h["Content-Type"] = "application/json"
        data = json.dumps(body).encode()
    req = urllib.request.Request(BASE + path, data=data, method=method, headers=h)
    try:
        with urllib.request.urlopen(req) as res:
            raw = res.read()
            return res.status, (json.loads(raw) if raw else None)
    except urllib.error.HTTPError as e:
        raw = e.read()
        try:
            return e.code, (json.loads(raw) if raw else None)
        except ValueError:
            return e.code, None


def pointer(*parts):
    return "/".join(p.replace("~", "~0").replace("/", "~1") for p in parts)


def check(method, template, status=200, path=None, body=None, token=True):
    """Calls the route and validates the answer against the contract's response schema."""
    path = path or template
    label = f"{method} {path} {status}"
    op = openapi["paths"].get(template, {}).get(method.lower())
    if op is None:
        say(False, label, f"{method} {template} is not in the contract's openapi.json")
        return None
    code, got = call(method, "/api/v1" + path, body, token)
    if code != status:
        say(False, label, f"answered {code}: {json.dumps(got)[:300]}")
        return None
    resp = op["responses"].get(str(status))
    if resp is None:
        say(False, label, f"status {status} is not declared for {method} {template}")
        return got
    where = ["paths", template, method.lower(), "responses", str(status)]
    if "$ref" in resp:  # a shared response: #/components/responses/<name>
        where = resp["$ref"].removeprefix("#/").split("/")
        resp = openapi["components"]["responses"][where[-1]]
    if "content" not in resp:
        say(got is None, label, "the contract declares no body")
        return got
    ref = OPENAPI_URI + "#/" + pointer(*where, "content", "application/json", "schema")
    v = Draft202012Validator({"$ref": ref}, registry=registry, format_checker=formats)
    errors = sorted(v.iter_errors(got), key=lambda e: list(e.absolute_path))
    say(not errors, label, "; ".join(f"{'/'.join(map(str, e.absolute_path)) or '(root)'}: {e.message[:200]}" for e in errors[:5]))
    return got


# Discovery and public reads.
check("GET", "/manifest", token=False)
check("GET", "/settings", token=False)
check("GET", "/dictionary", token=False)
check("GET", "/menus", token=False)
check("GET", "/menus/{id}", path="/menus/primary", token=False)
check("GET", "/taxonomies", token=False)
kind = {"blog": "post", "corporate": "page", "shop": "page"}.get(PRESET, "page")
entries = check("GET", "/entries", path=f"/entries?kind={kind}")
if entries and entries.get("data"):
    check("GET", "/entries/{id}", path="/entries/" + entries["data"][0]["id"])
terms = check("GET", "/terms")
if terms and terms.get("data"):
    check("GET", "/terms/{id}", path="/terms/" + terms["data"][0]["id"])
comments = check("GET", "/comments")
if comments and comments.get("data"):
    check("GET", "/comments/{id}", path="/comments/" + comments["data"][0]["id"])

# Writes answer the stored record.
made = check("POST", "/entries", 201, body={"kind": kind, "title": "Contract check", "content": "hello"})
if made:
    check("PUT", "/entries/{id}", path="/entries/" + made["id"], body={"title": "Contract check 2"})
    revs = check("GET", "/revisions", path="/revisions?entry_id=" + made["id"])
    if revs and revs.get("data"):
        check("GET", "/revisions/{id}", path="/revisions/" + revs["data"][0]["id"])
    check("DELETE", "/entries/{id}", 204, path="/entries/" + made["id"])
check("PUT", "/settings/{key}", path="/settings/contract_check", body={"value": "yes"})
check("GET", "/settings/{key}", path="/settings/contract_check")

# Media: a 3x2 PNG, so width and height are known.
png = bytes.fromhex(
    "89504e470d0a1a0a0000000d49484452000000030000000208020000001216f14d0000001049444154"
    "789c63f8cfc000410c70160041d205fb87f0b9480000000049454e44ae426082"
)
media = check("POST", "/media", 201, body={"filename": "dot.png", "data": base64.b64encode(png).decode(), "alt": "dot"})
if media:
    say(media.get("width") == 3 and media.get("height") == 2, "POST /media: width 3, height 2", json.dumps(media))
    say(bool(media.get("created_at")), "POST /media: created_at", json.dumps(media))
listed = check("GET", "/media")
if media:
    check("DELETE", "/media/{id}", 204, path="/media/" + media["id"])

# Runtime content types.
ct = check("POST", "/content-types", 201, body={"name": "Recipe", "slug": "contract-recipe", "fields": [
    {"name": "title", "label": "Title", "type": "text", "required": True},
    {"name": "site", "label": "Site", "type": "url"},
    {"name": "price", "label": "Price", "type": "money"},
    {"name": "level", "label": "Level", "type": "select", "options": "easy:Easy, hard:Hard"},
]})
check("GET", "/content-types")
if ct:
    check("GET", "/content-types/{id}", path="/content-types/" + ct["slug"])
    man = check("GET", "/manifest", token=False)
    rec = next((r["record"] for r in (man or {}).get("resources", []) if r["record"]["id"] == "contract-recipe"), None)
    fields = {f["id"]: f for f in (rec or {}).get("fields", [])}
    want = {"field:site": ("string", ["fastygo.codex/uri"], None), "field:price": ("number", ["fastygo.codex/money"], None),
            "field:level": ("select", [], None), "field:title": ("text", [], None)}
    for fid, (ty, rules, hint) in want.items():
        f = fields.get(fid, {})
        ok = f.get("type") == ty and [r["name"] for r in f.get("rules", [])] == rules and f.get("ui_hint") == hint
        say(ok, f"manifest {fid}: Codex type {ty}", json.dumps(f))
    say(fields.get("field:level", {}).get("options") == [{"value": "easy", "label": "Easy"}, {"value": "hard", "label": "Hard"}],
        "manifest field:level: options", json.dumps(fields.get("field:level")))
    check("DELETE", "/content-types/{id}", 204, path="/content-types/" + ct["slug"])

# Codex field types only, in every record type of the manifest.
CODEX_TYPES = {"text", "string", "textarea", "richtext", "markdown", "number", "boolean", "select", "datetime", "json",
               "object", "relation", "collection", "computed", "encrypted"}
code, man = call("GET", "/api/v1/manifest", token=False)
bad = [f"{r['record']['id']}.{f['id']}={f['type']}" for r in man["resources"] for f in r["record"].get("fields", []) if f["type"] not in CODEX_TYPES]
say(not bad, "manifest: only Codex field types", ", ".join(bad))

# Tokens: the record never carries a secret or a hash.
issued = check("POST", "/tokens", 201, body={"name": "contract-check", "scopes": ["entries:read"], "days": 1})
toks = check("GET", "/tokens")
if issued:
    say(issued["token"].startswith("bty_") and "token_hash" not in json.dumps(toks), "tokens: bty_ secret once, no hash")
    check("DELETE", "/tokens/{id}", 204, path="/tokens/" + issued["record"]["id"])
check("GET", "/graph")

# Users and roles (users:read): never a password, a hash or a token secret.
users = check("GET", "/users")
if users and users.get("data"):
    check("GET", "/users/{id}", path="/users/" + users["data"][0]["id"])
check("GET", "/users/{id}", 404, path="/users/contract-check-nobody")
roles = check("GET", "/roles")
raw = json.dumps([users, roles]).lower()
say(not any(w in raw for w in ("hash", "argon2", "$2y$", "bty_")), "users and roles: no password hash or secret")
code, _ = call("GET", "/api/v1/users", token=False)
say(code == 401, "GET /users without a token: 401", f"answered {code}")

# Orders (commerce sites only): listed in the site's openapi.json exactly when it serves them.
code, _ = call("GET", "/api/v1/orders")
_, own = call("GET", "/api/v1/openapi.json", token=False)
say((code != 404) == ("/orders" in (own or {}).get("paths", {})), "orders: served exactly when the site's openapi.json lists them",
    f"GET /orders answered {code}")
if code != 404:
    orders = check("GET", "/orders")
    if orders and orders.get("data"):
        first = orders["data"][0]
        check("GET", "/orders/{id}", path="/orders/" + first["id"])
        check("GET", "/orders/{id}", path="/orders/" + first["number"])
        lines = sum(l["total_minor"] for l in first["lines"])
        say(first["subtotal_minor"] == lines and all(isinstance(l["total_minor"], int) for l in first["lines"]),
            "orders: integer minor units, subtotal = sum of lines", json.dumps(first)[:300])
    check("GET", "/orders", path="/orders?status=paid&customer_email=BUYER@example.com")
    check("GET", "/orders/{id}", 404, path="/orders/contract-check-nobody")
    code, _ = call("GET", "/api/v1/orders", token=False)
    say(code == 401, "GET /orders without a token: 401", f"answered {code}")

# The site's own description stays inside the contract.
code, own = call("GET", "/api/v1/openapi.json", token=False)
extra = [f"{m.upper()} {p}" for p, ops in (own or {}).get("paths", {}).items() for m in ops
         if m in ("get", "post", "put", "patch", "delete") and m not in openapi["paths"].get(p, {})]
say(code == 200 and own.get("openapi", "").startswith("3.1") and not extra, "GET /openapi.json: routes of the contract", ", ".join(extra))
code, tools = call("GET", "/api/v1/mcp-tools.json", token=False)
known = {t["name"]: t for t in tools_doc["tools"]}
known.update({t["name"]: t for t in tools_doc.get("proposed", {}).get("tools", [])})
v = Draft202012Validator({"$ref": "https://schema.buildy.tw/mcp-tools.schema.json"}, registry=registry, format_checker=formats)
errs = [e.message[:160] for e in v.iter_errors(tools)] if code == 200 else [f"answered {code}"]
say(not errs, "GET /mcp-tools.json: mcp-tools.schema.json", "; ".join(errs[:3]))
if code == 200:
    unknown = [t["name"] for t in tools.get("tools", []) if t["name"] not in known]
    drift = [t["name"] for t in tools.get("tools", []) if t["name"] in known and t.get("scope") != known[t["name"]].get("scope")]
    say(not unknown and not drift, "GET /mcp-tools.json: tools and scopes of the contract", f"unknown {unknown}, scope drift {drift}")

print(f"\n{len(FAILED)} failed" if FAILED else "\ncontract check passed")
sys.exit(1 if FAILED else 0)
