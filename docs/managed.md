# Managed mode (BuildY)

BuildY can move a project from its SQLite file to its own PostgreSQL database ("managed mode").
On such a project the host builds the site with the PostgreSQL driver
(`--features laravel-rust/database-postgres,fasty-admin/postgres`) and starts it with:

| Variable | Value |
|---|---|
| `DB_CONNECTION` | `postgres` |
| `DATABASE_URL` | the project's `postgres://` URL (never written to the project tree) |
| `BUILDY_MANAGED` | `1` |
| `BUILDY_LOCALE` | the contract locale of every record (BCP 47, default `en`) |
| `SEED_DEMO` | `false` |

`crates/managed` (`ManagedServiceProvider`, registered in `src/app.rs`) then adds the contract
API, its `api_tokens` migration and three console commands. Without `BUILDY_MANAGED=1`, or with a
SQLite `DATABASE_URL`, it registers nothing: `/api/v1/...` is a plain 404 and an unmanaged
database never gets the `api_tokens` table. A default `cargo run -- dev`
stays on SQLite.

A **headless** build (`--features headless`, `docs/admin.md`) has no `/admin`; everything the
panel edits is reachable here instead: entries of every kind (also runtime content types),
the content types themselves, terms, comments, the menu, settings, media (upload, list,
delete) and revisions (list, restore). Build a managed headless site with
`--no-default-features --features headless,<preset>,laravel-rust/database-postgres,fasty-admin/postgres`.

The Go twin is `internal/managed` in fastygo/laravel-starter; both serve the same JSON. The Rust
add-on covers the read API, tokens, writes with revisions, runtime content types, media upload and
delete, revision restore and the site graph (below).

## `/mcp`

`POST /mcp` speaks JSON-RPC 2.0 (MCP "streamable HTTP", JSON replies only, no sessions) with the
same bearer tokens and scopes as `/api/v1`. It has 37 tools (entries, terms, comments, menu,
settings and one settings key, revisions and restore, media upload and delete, runtime content
types, graph, taxonomies, dictionary); `tools/list` shows a token only the
tools its scopes allow. A tool that fails answers `isError: true` with `structuredContent`
(`error`, `field`, `message`; a strict-mode conflict carries the diff). Notifications get 202,
batches work, `GET` and `DELETE` are 405, and a request from another origin is refused (403).

The tools, scopes, presets (`recommended` is the default BuildY Studio preselects) and the
transport come from the shared contract [buildytech/mcp](https://github.com/buildytech/mcp)
(`contract/tools.json`, reference in its `docs/mcp-tools.md`): the crate `buildy-mcp`, pinned in
`crates/managed/Cargo.toml` by commit (`rev`, contract 0.3.0, not tagged yet; a release tag
replaces it). This add-on only implements the handlers
(`crates/managed/src/mcp.rs`); a test fails when a contract tool has no handler. CI runs the
contract's conformance suite at the pinned tag or commit against blog and corporate content.

Services take product metadata (`stage`, `action_label`, `action_href`,
`secondary_action_label`, `secondary_action_href`) through `create_entry`/`update_entry` and
REST; links must be relative paths (`/contact`) or `http(s)` URLs. The manifest lists every
kind's metadata keys as fields with `namespace: "metadata"`. `create_comment` (and
`POST /api/v1/comments`, scope `comments:write`) adds an approved comment to a post.
`get_dictionary` answers an empty dictionary: this starter's UI strings live in its templates,
not in `resources/lang` (the Go twin answers its `resources/lang` strings).

## The API

Codex v0.4.0 records (<https://schema.buildy.tw/>). The starter's tables stay the storage:

| Contract | Starter |
|---|---|
| entries `post` | `posts` (blog), excerpt, category and tags as `terms`, `featured` as `pinned` |
| entries `page`, `service`, `case` | `pages`, `services`, `cases` (corporate), `position` as `order` |
| entries `<type slug>` | published `content_records` of runtime content types, declared fields as `metadata["field:<name>"]` |
| terms, taxonomies | `categories` (`category`) and `tags` (`tag`), flat |
| comments | `comments` (`pending` is `hold`) |
| menus `primary` | published pages with `show_in_nav`, by position |
| settings | `SITE_NAME` (or the preset's name), the `description` setting |

| Route | Without a token | Notes |
|---|---|---|
| `GET /api/v1/manifest` | yes | record types of the running preset (`capabilities: ["read", "write"]`); a runtime content type's record id is its slug (`/content-types/{slug}`); no keys beyond Codex `manifest.schema.json`; field types are Codex field types only (below) |
| `GET /api/v1/openapi.json` | yes | the contract's OpenAPI document of these routes (below, "Contract check") |
| `GET /api/v1/mcp-tools.json` | yes | the MCP tools `POST /mcp` serves, as the contract lists them |
| `GET /api/v1/entries` | published only | `kind`, `status`, `q`, `locale`, `visibility`, `page`, `per_page` (max 100) |
| `GET /api/v1/entries/{id}` | published only | |
| `GET /api/v1/terms`, `/terms/{id}`, `/taxonomies` | yes | `taxonomy` |
| `GET /api/v1/comments`, `/comments/{id}` | approved comments of published posts | `entry_id`, `status`; every status with `comments:read` |
| `GET /api/v1/menus`, `/menus/{id}` | yes | `primary` only |
| `GET /api/v1/settings`, `/dictionary` | yes | |
| `GET /api/v1/tokens` | no | scope `tokens:write`; never secrets or hashes |
| `GET /api/v1/users`, `/users/{id}` | no | scope `users:read`; the panel accounts (`admin_users`) as ui8kit/contract `user.schema.json`: `display_name`, `email`, `roles`, `status`, `identities` (`password` with the login, or `oidc` with the subject); filters `role`, `q`; never a password hash |
| `GET /api/v1/roles` | no | scope `users:read`; `{data: [role]}`: `admin`, `editor`, `viewer` with the API scopes and panel capabilities each grants (`crates/managed/src/users.rs`) |
| `POST /api/v1/entries` | no | scope `entries:write`; body `{kind, title, ...}`; 201, a draft unless `status` is sent |
| `PUT\|PATCH /api/v1/entries/{id}` | no | scope `entries:write`; only the fields sent change |
| `DELETE /api/v1/entries/{id}` | no | scope `entries:write`; 204 |
| `POST /api/v1/terms`, `PUT\|DELETE /terms/{id}` | no | scope `terms:write`; `taxonomy_id` `category` or `tag` (tags have no description) |
| `PUT\|DELETE /api/v1/comments/{id}` | no | scope `comments:write`; `status` approved, hold or spam; `content` |
| `PUT /api/v1/menus/primary` | no | scope `menus:write`; `{items: [{target: {kind: "page", id}}]}` sets `show_in_nav` and the order |
| `PUT /api/v1/settings` | no | scope `settings:write`; the `description` (the title is `SITE_NAME`) |
| `GET /api/v1/settings/{key}` | no | scope `settings:read`; one row of the settings table `{key, value, version, updated_at}`; 404 when missing |
| `PUT /api/v1/settings/{key}` | no | scope `settings:write`; `{value}` (string, number or boolean; `null` clears); creates the row when missing; key `^[a-z][a-z0-9_]{0,79}$`; `title` and `site_name` are a 422 (the title is `SITE_NAME`); `description` is the row `PUT /settings` changes |
| `GET /api/v1/content-types`, `/content-types/{id}` | no | scope `types:read`; the runtime content types (`/admin/types`) with their fields and record count; `{id}` is the id or the slug |
| `POST /api/v1/content-types` | no | scope `types:write`; `{name, slug, description, icon, fields: [{name, label, type, required, options, relation, help}]}`; the panel's rules (field types, a select needs options, a relation a target); `options` is `"a:A, b:B"`, a list of strings or of `{value, label}`; the slug starts with a letter and is not a built-in kind, a table or a panel page; 201 |
| `PUT /api/v1/content-types/{id}` | no | scope `types:write`; the keys sent change (`fields` replaces the list); records keep their documents |
| `DELETE /api/v1/content-types/{id}` | no | scope `types:write`; the type and its records (each record's last snapshot is kept as a `deleted` revision); 204 |
| `DELETE /api/v1/media/{id}` | no | scope `media:write`; removes the file from `$APP_DATA_DIR/media` and its row; links in entries are not changed; 204 |
| `POST /api/v1/revisions/{id}/restore` | no | scope `entries:write`; puts the entry back to that snapshot as a new version (reason `restored`): 200, or 201 when the entry was deleted and is re-created with the same id |
| `POST /api/v1/media` | no | scope `media:write`; multipart (`file`, `alt`) or JSON `{filename, data: base64, alt}`; PNG, JPEG or WebP sniffed from the bytes, at most 5 MB; 201 `{id, url, mime, size, alt, width, height, markdown, created_at}` (ui8kit/contract `media.schema.json`; `width` and `height` are pixels read from the file header, absent for files uploaded before they were stored); the file is stored in `$APP_DATA_DIR/media` and served at `/media/<file>` |
| `GET /api/v1/media` | no | scope `entries:read`; `q` matches the file name or alt; the same record as `POST /media` answers, newest first |
| `GET /api/v1/graph` | no | scope `graph:read`; routes, record types, entries and terms with their links (not in Codex); drafts only with `entries:read` |
| `GET /api/v1/revisions`, `/revisions/{id}` | no | scope `revisions:read`; `entry_id` narrows; newest first |

**Manifest field types.** Every field of the manifest has a Codex field type (`text`, `string`,
`textarea`, `markdown`, `number`, `boolean`, `select`, `datetime`, `json`, `relation`), as
ui8kit/contract `CONTENT_FIELD_MANIFEST_V1` (`x-manifest-projection` of content-type.schema.json)
projects the panel's field types; the panel type survives as a Codex rule or a `ui_hint`:

| Panel type | Manifest field |
|---|---|
| `text`, `textarea`, `markdown`, `number`, `select`, `boolean`, `datetime`, `json`, `relation` | the same type |
| `email`, `date`, `image`, `file`, `slug`, `color` | `string` with `ui_hint` = the panel type |
| `url` | `string`, rule `fastygo.codex/uri` |
| `money` | `number`, rule `fastygo.codex/money` (integer minor units) |
| `relation_many` | `relation`, `ui_hint: "many"` |

A select lists its `options` (`[{value, label}]`) and a required field has `required: true`. The
metadata of the built-in kinds maps the same way: `integer` is `number` with rule
`fastygo.codex/integer`, `media` is `string` with `ui_hint: "image"`, `href` (a path on this
site or an http(s) URL) is `string` with `ui_hint: "href"`, `id` is `relation`, `date` is
`string` with `ui_hint: "date"`. The panel keeps its own widgets (`crates/admin`); only the API
speaks Codex types.

## Writes and revisions

Every write answers the stored record with its new `version` (also as `ETag: W/"<n>"`) and
`X-Buildy-Conflict-Policy`. Bodies hold only the fields to change; unknown fields, an unknown
`kind`, a slug that is not `[a-z0-9-]`, a status the table does not store, a term that does not
exist or a locale other than the site's are a `422` `{error: "invalid", field, message}` and
change nothing. Slugs stay unique (`hello`, `hello-2`, ...). Dates are RFC 3339 UTC (`Z` or
`+00:00`). `X-Buildy-Source: studio|agent` (else `api`) is recorded on the revision.

The conflict policy is last-write-wins (the Regular license): any save updates the row, bumps
`version` and appends a revision (`snapshot` after the save, or before a delete), so history is
never lost. With `BUILDY_STRICT_VERSIONS=1` (Extended) a write that names a stale `version`
(body or `If-Match`) is a `409` `{error: "conflict", details: {current_version, your_version,
diff, current}}`. The `version` columns and the `revisions` table come from the add-on's second
migration (only on a managed project). Saves made in the site's own `/admin` do not write a
revision yet (the Go twin does; pending in Rust, `docs/parity.md`).

**Runtime content types.** A record of a type made in `/admin/types` (or with
`POST /content-types`) is an entry of `kind` = the type's slug. `POST|PUT|DELETE /entries` write
it with `title`, `slug` (unique within the type), `status` (`draft` or `published`) and
`metadata: {"field:<name>": {value}}` (or the bare value) for the type's fields, validated as the
panel validates them (a select takes its options, a number a number, a required field must be
there). Other entry fields (`content`, `excerpt`, ...) are a 422. Without a top-level `title`
the record's `title` or `name` field is used. Versions and revisions work as for built-in kinds.

**Restore.** `POST /revisions/{id}/restore` sends the snapshot's fields back through the normal
update (so validation, the version bump and strict mode apply; `If-Match` is honoured). A deleted
entry is re-created with its old id and the next version after its last revision; a slug taken
meanwhile gets a suffix. A revision of a kind the site no longer has is a 409.

Lists answer `{"data": [...], "page", "per_page", "total"}`. Errors answer
`{"error", "message"}`; a malformed, unknown, revoked or expired token is a 401 with
`WWW-Authenticate: Bearer realm="buildy"`.

## Tokens

`Authorization: Bearer bty_<10-char prefix>_<40-char secret>`. Only the SHA-256 of the secret is
stored (`api_tokens.token_hash`); the prefix is the lookup key. Tokens expire (default 90 days,
at most 365), can be revoked at once, and record `last_used_at` at most once a minute. A `:write`
scope grants the matching `:read`. Scopes: `entries`, `terms`, `comments`, `menus`, `settings`
(`:read`/`:write`), `types` (`:read`/`:write`, the runtime content types), `media:write`,
`graph:read`, `revisions:read`, `users:read` (users and roles: emails and identities are personal
data), `tokens:write`. A token created without `--scopes` gets every scope but `users:read` and
`tokens:write` (ui8kit/contract `EXPLICIT_SCOPES_V1`): those two are given only by name.

```sh
site managed:token-create --name agent --scopes entries:read,terms:read --days 30   # {token, record}
site managed:token-list                                                             # {data: [...]}
site managed:token-revoke <id>                                                      # {revoked: true}
```

The host issues tokens with these commands (Studio "Connect agent"); the secret is printed once.
Over REST, with a `tokens:write` token (the same routes and answers in the Go twin):

```sh
GET    /api/v1/tokens        # {data: [...]}, never a secret or hash
POST   /api/v1/tokens        # {name, scopes, days} -> 201 {token, record}, Cache-Control: no-store; 422 on bad input
DELETE /api/v1/tokens/{id}   # 204; 404 when there is no such active token
```

## Commerce (optional, off by default)

A build with the `commerce` cargo feature (`cargo build --features commerce`, also with
`headless`) adds the commerce records of ui8kit/contract managed/v1: the migration in
`crates/managed/database/commerce` creates `commerce_orders`, `commerce_order_lines`,
`commerce_payments`, `commerce_refunds` and `commerce_entitlements` (columns of `order.schema.json`,
`payment.schema.json`, `refund.schema.json`, `entitlement.schema.json`; money in integer minor units
`*_minor`, one ISO 4217 currency per record; `commerce_*` names because the shop preset's own
`orders` table is a different, panel-edited record). The API serves the orders read only:

| Route | Notes |
|---|---|
| `GET /api/v1/orders` | scope `orders:read`; newest first, with their lines; filters `status`, `customer_email` (exact, case-insensitive), `q` (part of the number), paging |
| `GET /api/v1/orders/{id}` | scope `orders:read`; by id or number; 404 otherwise |

`orders:read` exists only in such a build (customer emails are personal data); a token without a
scope list never gets it: personal data is not given to an agent by default (ui8kit/contract
`EXPLICIT_SCOPES_V1`), so name `orders:read` when creating the token that reads orders. `GET /api/v1/openapi.json`
lists the order routes only in a commerce build. Nothing writes these tables yet: payments, refunds
and entitlements have no route, and orders come from the host (a checkout, an import). A default
build has none of it: no tables, no routes, no scope (`crates/managed/src/commerce.rs`; CI job
`commerce`).

## Contract check

A commerce build is checked with `EXTRA_SCOPES=orders:read scripts/contract-check.sh <preset>`: the
script loads one paid order with its lines, payment, refund and entitlement
(`scripts/contract-commerce.sql`, amounts that pass the contract's program checks) and validates
`GET /orders` and `/orders/{id}` (by id and by number, 404, 401 without a token).

The API serves the contract's own documents, vendored from ui8kit/contract `public/` at a pinned
commit in ``crates/managed/contract`` (`README.md` there names the commit; `scripts/contract-sync.sh <commit>`
moves the pin):

- `GET /api/v1/openapi.json`: the contract's `openapi.json` (OpenAPI 3.1, every route with its
  scope and its response schema by URL), with `servers` = `/api/v1` and without the order routes
  (only a commerce site serves them);
- `GET /api/v1/mcp-tools.json`: the contract's `mcp-tools.json`, only the tools `POST /mcp`
  implements (the pinned buildytech/mcp tools), without the `proposed` part.

`scripts/contract-check.sh <blog|corporate>` starts a managed build on an empty PostgreSQL
database, issues a token with every scope and runs `scripts/contract-check.py`: each answer
(reads, writes, media upload, content types, tokens, revisions, graph) is validated against the
response schema the contract's `openapi.json` declares for that route and status, with the
vendored record schemas (JSON Schema 2020-12, `jsonschema` 4.26.0, `date-time` checked). It also
checks that every manifest field has a Codex field type, that an upload answers `width` and
`height`, and that the site's `openapi.json` and `mcp-tools.json` stay inside the contract. CI runs
it in the `postgres` job, on the full and the headless build. Both scripts are the same files in
both starters.

```sh
python3 -m venv /tmp/cc && /tmp/cc/bin/pip install jsonschema==4.26.0
DATABASE_URL=postgres://site:site@127.0.0.1:5432/contract_blog PYTHON=/tmp/cc/bin/python scripts/contract-check.sh blog
```

## Checking it

```sh
cargo build --features laravel-rust/database-postgres,fasty-admin/postgres
DATABASE_URL=postgres://site:site@127.0.0.1:5432/site_blog scripts/managed-smoke.sh blog
```

`tests/managed.rs` checks that nothing is mounted without the switch (or on SQLite with the flag),
and runs the API on the in-memory SQLite test database through
`ManagedServiceProvider::for_tests` (the adapter only uses portable queries).

The script starts the binary with `BUILDY_MANAGED=1` on an empty database, checks every route,
adds a draft (hidden without a token, visible with `entries:read`), and issues, lists and
revokes a token.
