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

The Go twin is `internal/managed` in fastygo/laravel-starter; both serve the same JSON. The Rust
add-on covers the read API and tokens; writes, revisions, media, the site graph and `/mcp` are Go
only for now (`docs/parity.md`).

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
| `GET /api/v1/manifest` | yes | record types of the running preset |
| `GET /api/v1/openapi.json` | yes | the routes below |
| `GET /api/v1/entries` | published only | `kind`, `status`, `q`, `locale`, `visibility`, `page`, `per_page` (max 100) |
| `GET /api/v1/entries/{id}` | published only | |
| `GET /api/v1/terms`, `/terms/{id}`, `/taxonomies` | yes | `taxonomy` |
| `GET /api/v1/comments`, `/comments/{id}` | approved comments of published posts | `entry_id`, `status`; every status with `comments:read` |
| `GET /api/v1/menus`, `/menus/{id}` | yes | `primary` only |
| `GET /api/v1/settings`, `/dictionary` | yes | |
| `GET /api/v1/tokens` | no | scope `tokens:write`; never secrets or hashes |

Lists answer `{"data": [...], "page", "per_page", "total"}`. Errors answer
`{"error", "message"}`; a malformed, unknown, revoked or expired token is a 401 with
`WWW-Authenticate: Bearer realm="buildy"`.

## Tokens

`Authorization: Bearer bty_<10-char prefix>_<40-char secret>`. Only the SHA-256 of the secret is
stored (`api_tokens.token_hash`); the prefix is the lookup key. Tokens expire (default 90 days,
at most 365), can be revoked at once, and record `last_used_at` at most once a minute. A `:write`
scope grants the matching `:read`. Scopes: `entries`, `terms`, `comments`, `menus`, `settings`
(`:read`/`:write`), `media:write`, `graph:read`, `revisions:read`, `tokens:write`.

```sh
site managed:token-create --name agent --scopes entries:read,terms:read --days 30   # {token, record}
site managed:token-list                                                             # {data: [...]}
site managed:token-revoke <id>                                                      # {revoked: true}
```

The host issues tokens with these commands (Studio "Connect agent"); the secret is printed once.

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
