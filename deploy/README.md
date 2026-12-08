# Deploy

One binary, one data directory, Caddy in front for TLS. Plain systemd on a VM is shown;
an [Incus](https://linuxcontainers.org/incus/) container works the same (section 6).

```
internet ── Caddy :443 ── site 127.0.0.1:8000 ── /var/lib/site
                                               ├─ database.sqlite (+ -wal, -shm)
                                               ├─ media/          uploads
                                               ├─ app.key         generated once (0600)
                                               └─ initial-admin-password  only if no strong ADMIN_PASSWORD
```

## Rules

- `APP_ENV=production`, `APP_DEBUG=false`, `APP_URL=https://<your domain>`. In production the
  app answers **only** the host in `APP_URL` (other hosts get 400).
- Styles and scripts are linked as root-relative `/vendor/ui/…` URLs. You do not need
  `ASSET_URL` when the site is served at the domain root (the usual Caddy setup). Set
  `ASSET_URL` only if a proxy mounts the app under a path prefix (for example `/p/abc`,
  no trailing slash); the proxy must forward that prefixed path to the app's `/vendor/…`.
- The site listens on loopback; only Caddy is public. `/healthz` returns 200 when the app is up.
- No secrets in git. The real env file is `/etc/site/site.env` (mode 0640).
- The first admin needs a strong `ADMIN_PASSWORD` (12+ characters, not `password`). Without
  one, production creates the admin with a random password in
  `$APP_DATA_DIR/initial-admin-password` (mode 0600, never logged). The default `password`
  never signs in when `APP_ENV=production`. Manage accounts with `site admin:user`.
- Back up the data directory off the host (section 5), and the PostgreSQL database if you use
  one. Test a restore.

## Database: SQLite (default) or PostgreSQL

SQLite needs nothing: the file lives in the data directory. PostgreSQL is opt-in: build the
binary with the postgres features, create a database and a user, then set two variables in
`/etc/site/site.env`:

```sh
cargo build --locked --release --features laravel-rust/database-postgres,fasty-admin/postgres
sudo -u postgres createuser site --pwprompt
sudo -u postgres createdb site --owner site
```

```ini
DB_CONNECTION=postgres
DATABASE_URL=postgres://site:PASSWORD@127.0.0.1:5432/site?sslmode=disable
```

The default build has no PostgreSQL driver (Cargo features `database-postgres`,
`fasty-admin/postgres`). Percent-encode odd characters in the password (`p@ss` becomes
`p%40ss`); use `?sslmode=require` for a remote server. Migrations and seeds run on start exactly
as on SQLite. Uploads, `app.key` and `initial-admin-password` still live in the data directory.
Moving an existing site from SQLite to PostgreSQL is not automated: start the new database empty
and re-enter the content.

## 1. Build

On a machine with the toolchain from `rust-toolchain.toml`:

```sh
make verify
make release                      # target/release/site
```

Or download `site-<target>.tar.gz` from the repository's GitHub Releases (built by
`.github/workflows/release.yml` for Linux x86_64/arm64, macOS and Windows).

## 2. Install (systemd)

```sh
sudo useradd --system --home /var/lib/site --create-home --shell /usr/sbin/nologin site
sudo install -m 0755 target/release/site /usr/local/bin/site
sudo install -d -o root -g site -m 0750 /etc/site
sudo install -m 0640 -g site deploy/site.env.example /etc/site/site.env
sudoedit /etc/site/site.env      # APP_URL, APP_PRESET, SITE_NAME, ADMIN_EMAIL, ADMIN_PASSWORD
sudo install -m 0644 deploy/site.service /etc/systemd/system/site.service
sudo install -D -m 0644 deploy/journald-site.conf /etc/systemd/journald.conf.d/site.conf
sudo systemctl daemon-reload
sudo systemctl enable --now site
curl -fsS http://127.0.0.1:8000/healthz -H "Host: example.com"   # 200
```

On start the service runs `site migrate --force` and `site db:seed --force` as separate
`ExecStartPre` steps (the seed creates the first admin when none exists; demo content only
with `SEED_DEMO=true`), then `site serve` with `AUTO_MIGRATE=false`, so serving never changes
the schema. Check what ran with `sudo -u site sh -c 'set -a; . /etc/site/site.env; site
migrate:status'`. Migrations only add (tables, columns): then rolling back the binary keeps
working on the newer database. Manage users:

```sh
sudo -u site sh -c 'set -a; . /etc/site/site.env; site admin:user owner@example.com --role admin'
```

`admin:user` never takes the password as an argument (it would show in `ps` and shell
history): in a terminal it asks twice; in a script, pipe it on stdin:
`printf '%s\n' "$NEW_PASSWORD" | sudo -u site sh -c 'set -a; . /etc/site/site.env; site admin:user owner@example.com'`.
Without a strong `ADMIN_PASSWORD`, read the first password once with
`sudo cat /var/lib/site/initial-admin-password`, sign in, change it, then delete the file.

## 3. Caddy

Install Caddy, copy `deploy/Caddyfile.example` into `/etc/caddy/Caddyfile`, replace
`example.com`, then `sudo systemctl reload caddy`. Caddy obtains the certificate. Check:

```sh
curl -sI https://example.com/ | grep -i strict-transport-security
curl -fsS https://example.com/healthz
curl -s -o /dev/null -w '%{http_code}\n' https://example.com/admin      # 302 to /admin/login
```

`TRUSTED_PROXIES=127.0.0.1,::1` (default) lets the app see real client addresses through
Caddy, so form throttling works per visitor. If Caddy runs elsewhere, put its address there.
Never set `TRUSTED_PROXIES=*`: any client could then fake `X-Forwarded-For` and get a fresh
rate-limit bucket on every request.

**Idle connections.** Since laravel-rust 0.3.0 the app closes a connection that sends no request
for 75 seconds (`SERVER_IDLE_TIMEOUT` in seconds, `0` disables it; active requests, streams and
upgraded connections are not affected). Caddy keeps idle upstream connections for 2 minutes by
default, so after a quiet spell it could reuse a connection the app already closed and answer
502, mostly on non-idempotent requests such as form POSTs. `deploy/Caddyfile.example` therefore
sets a shorter upstream keepalive:

```caddyfile
reverse_proxy 127.0.0.1:8000 {
	transport http {
		keepalive 60s
	}
}
```

If you change `SERVER_IDLE_TIMEOUT`, keep it above Caddy's `keepalive`. The
`Content-Security-Policy` in the example still allows `style-src 'unsafe-inline'`: the
framework's error pages have inline `<style>`, and they only carry a CSP nonce when the app
sets one per request, which the starter does not (`docs/laravel-rust-gaps.md`).

## 4. Every deploy

```sh
make verify && make release
# Online copy of the live database (WAL mode): never `cp` the file while the site runs.
sudo -u site sqlite3 /var/lib/site/database.sqlite ".backup '/var/lib/site/database.pre-deploy.sqlite'"
# or, same result: sudo -u site sqlite3 /var/lib/site/database.sqlite "VACUUM INTO '/var/lib/site/database.pre-deploy.sqlite'"
# PostgreSQL instead (DATABASE_URL from /etc/site/site.env):
#   pg_dump --format=custom --file /var/lib/site/database.pre-deploy.dump "$DATABASE_URL"
sudo install -m 0755 target/release/site /usr/local/bin/site
sudo systemctl restart site          # migrations run on start
curl -fsS https://example.com/healthz
```

Rollback: reinstall the previous binary and, if a migration broke data, stop the service,
move `database.sqlite-wal` and `database.sqlite-shm` aside, put the copy back as
`database.sqlite`, and start the service. (`.backup` needs the `sqlite3` CLI:
`apt install sqlite3`; `VACUUM INTO` fails if the target file already exists.)

## 5. Backups

SQLite runs in WAL mode; copy it with the online backup, not `cp` of a live file:

```sh
sudo -u site deploy/backup.sh /var/lib/site /var/backups/site    # needs the sqlite3 CLI
restic -r s3:https://s3.example.com/site backup /var/backups/site
restic -r s3:https://s3.example.com/site forget --keep-daily 7 --keep-weekly 4 --keep-monthly 6 --prune
```

PostgreSQL: the same script dumps the database with `pg_dump --format=custom` when
`DATABASE_URL` is a `postgres://` URL in its environment (it needs the PostgreSQL client tools,
not `sqlite3`):

```sh
sudo -u site env DATABASE_URL='postgres://site:PASSWORD@127.0.0.1:5432/site' deploy/backup.sh /var/lib/site /var/backups/site
# restore into an empty database, with the service stopped:
pg_restore --no-owner --dbname "postgres://site:PASSWORD@127.0.0.1:5432/site" /var/backups/site/database-<stamp>.dump
```

Back up `app.key` too: it encrypts session cookies; losing it signs everybody out (no data loss).
Schedule the backup with a systemd timer or cron. Restore = stop the service, put
`database.sqlite` (or restore the dump) and `media/` back, start the service.

## 6. Incus container

```sh
incus launch images:debian/13 site
incus config set site limits.memory 512MiB
incus file push target/release/site site/usr/local/bin/site --mode 0755
incus file push deploy/site.service site/etc/systemd/system/site.service
incus file push deploy/site.env.example site/etc/site/site.env --create-dirs --mode 0640
incus exec site -- useradd --system --home /var/lib/site --create-home --shell /usr/sbin/nologin site
incus exec site -- chgrp site /etc/site/site.env
incus exec site -- systemctl enable --now site
```

With Caddy on the host, set `SERVER_HOST=0.0.0.0` in the container's env, point Caddy at the
container address (`reverse_proxy 10.x.x.x:8000`), set `TRUSTED_PROXIES` to the bridge
gateway, and restrict port 8000 to the bridge (Incus network ACL or nftables). Snapshot
before each deploy: `incus snapshot create site pre-$(date +%Y%m%d-%H%M)` (a snapshot is
not a backup).

## 7. Docker (optional)

`Dockerfile` builds a static-ish binary and runs it as a non-root user with `/data` as the
data directory:

```sh
docker build -t fastyrusty-site .
# site.env: APP_URL, APP_PRESET, ADMIN_EMAIL, ADMIN_PASSWORD (12+ chars), TRUSTED_PROXIES
docker run -d -p 127.0.0.1:8000:8000 -v site-data:/data --env-file /etc/site/site.env fastyrusty-site
```

The image does not trust any proxy by default (`TRUSTED_PROXIES` stays `127.0.0.1,::1`, which
never matches the Docker bridge). Set it to your proxy's address as the container sees it,
such as the bridge gateway `172.17.0.1`; never `*`. Pass secrets with `--env-file`, not `-e`
on the command line.

## Checklist

- [ ] `make verify` passes; binary built from a clean, pushed commit
- [ ] `APP_ENV=production`, `APP_DEBUG=false`, https `APP_URL`
- [ ] strong `ADMIN_PASSWORD` (or `initial-admin-password` read and deleted), `SEED_DEMO=false`
- [ ] `TRUSTED_PROXIES` is loopback or the real proxy address, never `*`
- [ ] Caddy serves HTTPS, `/healthz` is 200 through Caddy
- [ ] backups scheduled and a restore tested
