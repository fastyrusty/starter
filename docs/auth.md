# Admin authentication

The panel only needs an `AdminUser` (`id`, `email`, `name`, `role`, `provider`,
`external_id`) whose id is in the session under `admin.id`. How the person proved who they
are is a driver detail, chosen by `ADMIN_AUTH`.

## `local` (default)

- Accounts live in `admin_users` with a bcrypt `password_hash` (`laravel::hash`).
- `db:seed` creates the first admin from `ADMIN_EMAIL` / `ADMIN_PASSWORD` when there is none.
- `site admin:user <email> <password> [--name N] [--role admin|editor]` creates or updates one.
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

Policies are in `crates/admin/src/auth.rs` (`ResourcePolicy`, `PanelPolicy`); adjust them
there. App pages outside `/admin` (CRM pipeline, kanban boards) use the same
`RequireAdmin` middleware.
