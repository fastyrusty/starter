# Deploy

One binary, one data directory, Caddy in front for TLS. Plain systemd on a VM is shown;
an [Incus](https://linuxcontainers.org/incus/) container works the same (section 6).

```
internet ── Caddy :443 ── site 127.0.0.1:8000 ── /var/lib/site
                                               ├─ database.sqlite (+ -wal, -shm)
                                               ├─ media/          uploads
                                               └─ app.key         generated once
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
- Change the first admin's password; manage accounts with `site admin:user`.
- Back up the data directory off the host (section 5). Test a restore.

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

On start the service runs `migrate` and `db:seed` (creates the first admin when none exists;
demo content only with `SEED_DEMO=true`), then serves. Manage users:

```sh
sudo -u site sh -c 'set -a; . /etc/site/site.env; site admin:user owner@example.com "<long password>" --role admin'
```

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

## 4. Every deploy

```sh
make verify && make release
sudo cp /var/lib/site/database.sqlite /var/lib/site/database.pre-deploy.sqlite   # or a snapshot
sudo install -m 0755 target/release/site /usr/local/bin/site
sudo systemctl restart site          # migrations run on start
curl -fsS https://example.com/healthz
```

Rollback: reinstall the previous binary and, if a migration broke data, restore the copy.

## 5. Backups

SQLite runs in WAL mode; copy it with the online backup, not `cp` of a live file:

```sh
sudo -u site deploy/backup.sh /var/lib/site /var/backups/site    # needs the sqlite3 CLI
restic -r s3:https://s3.example.com/site backup /var/backups/site
restic -r s3:https://s3.example.com/site forget --keep-daily 7 --keep-weekly 4 --keep-monthly 6 --prune
```

Back up `app.key` too: it encrypts session cookies; losing it signs everybody out (no data loss).
Schedule the backup with a systemd timer or cron. Restore = stop the service, put
`database.sqlite` and `media/` back, start the service.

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
docker run -d -p 127.0.0.1:8000:8000 -v site-data:/data \
  -e APP_URL=https://example.com -e APP_PRESET=corporate -e ADMIN_PASSWORD='<long password>' \
  fastyrusty-site
```

## Checklist

- [ ] `make verify` passes; binary built from a clean, pushed commit
- [ ] `APP_ENV=production`, `APP_DEBUG=false`, https `APP_URL`
- [ ] admin password changed, `SEED_DEMO=false` for a real site
- [ ] Caddy serves HTTPS, `/healthz` is 200 through Caddy
- [ ] backups scheduled and a restore tested
