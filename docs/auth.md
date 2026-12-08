# Admin authentication

The panel only needs an `AdminUser` (`id`, `email`, `name`, `role`, `provider`,
`external_id`) whose id is in the session under `admin.id`. How the person proved who they
are is a driver detail, chosen by `ADMIN_AUTH`.

## `local` (default)

- Accounts live in `admin_users` with a bcrypt `password_hash` (`laravel::hash`).
- `db:seed` creates the first admin from `ADMIN_EMAIL` / `ADMIN_PASSWORD` when there is none.
  In production (`APP_ENV=production`) a password that is `password`, starts with
  `change-me` or is shorter than 12 characters is not used: the admin gets a random
  24-character password, written to `$APP_DATA_DIR/initial-admin-password` (mode 0600, the
  log only names the file). Read it, sign in, change it, delete the file.
- In production the password `password` is refused at login even if an account still has it
  (for example a database copied from development).
- `site admin:user <email> [--name N] [--role admin|editor]` creates or updates one. The
  password is never an argument: a terminal prompts twice, otherwise the first line of stdin
  is used (`printf '%s\n' "$PW" | site admin:user me@example.com`). 8+ characters; in
  production 12+ and not the default.
- `/admin/login` is throttled (10 per minute per client), hashes the submitted password for unknown
  emails too (similar response time), and regenerates the session on success.

## `oidc` (Authfly, planned)

`admin_users` already has `provider` and `external_id` (unique) for this. The OIDC driver
will: redirect `/admin/login` to `ADMIN_OIDC_ISSUER` (authorization code + PKCE) with
`ADMIN_OIDC_CLIENT_ID`; on callback verify the ID token, look up or create the user by
`(provider = 'oidc', external_id = sub)`, map a claim to `role`, then put the id in the
session exactly like the local driver. Policies, middleware and handlers stay unchanged.
Until then `ADMIN_AUTH=oidc` makes the login form answer 501.

## Roles and policies

- `admin`: everything, including deletes and content-type management.
- `editor`: enter the panel, create and update records, upload media; no deletes, no
  content-type changes.

| Role | Enter panel | List | Create | Update | Delete | Content types |
|---|---|---|---|---|---|---|
| `admin` | yes | yes | yes | yes | yes | yes |
| `editor` | yes | yes | yes | yes | no | no |
| any other | no | no | no | no | no | no |

Read-only resources (`.read_only()`, e.g. order items) are never written by any role.

Policies are in `crates/admin/src/auth.rs` (`ResourcePolicy`, `PanelPolicy`); adjust them
there. The table above is `MATRIX` in `tests/permissions.rs`, which checks it over HTTP
(status and whether the write really happened): change a policy and that table together.
`tests/route_guard.rs` walks the route table: every `/admin` and `/app` route needs
`RequireAdmin` (guests get a redirect or 401), every write needs CSRF (cross-site without a token is 403 with `X-CSRF-Error: token-mismatch`) and every public write a `Throttle`. App pages outside `/admin` (CRM pipeline, kanban boards) use the same
`RequireAdmin` middleware.
