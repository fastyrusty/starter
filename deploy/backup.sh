#!/usr/bin/env bash
# Consistent SQLite backup + uploads, ready for restic/rsync. Run as root or the site user:
#   deploy/backup.sh /var/lib/site /var/backups/site
set -euo pipefail
umask 077   # backups hold the database and app.key: owner-only
DATA="${1:-/var/lib/site}"
OUT="${2:-/var/backups/site}"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$OUT"
# Online backup: safe while the site is running (WAL mode).
sqlite3 "$DATA/database.sqlite" ".backup '$OUT/database-$STAMP.sqlite'"
tar -C "$DATA" -czf "$OUT/media-$STAMP.tar.gz" media
[[ -f "$DATA/app.key" ]] && install -m 0600 "$DATA/app.key" "$OUT/app.key"
# Keep 14 local copies.
ls -1t "$OUT"/database-*.sqlite | tail -n +15 | xargs -r rm -f
ls -1t "$OUT"/media-*.tar.gz | tail -n +15 | xargs -r rm -f
echo "backup: $OUT/database-$STAMP.sqlite"
