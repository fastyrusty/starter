#!/usr/bin/env bash
# Consistent database backup + uploads, ready for restic/rsync. Run as root or the site user:
#   deploy/backup.sh /var/lib/site /var/backups/site
# SQLite (default): online .backup of $DATA/database.sqlite (needs the sqlite3 CLI).
# PostgreSQL: set DATABASE_URL=postgres://… (as in /etc/site/site.env) and the script runs
#   pg_dump --format=custom (needs the PostgreSQL client tools); restore with pg_restore.
set -euo pipefail
umask 077   # backups hold the database and app.key: owner-only
DATA="${1:-/var/lib/site}"
OUT="${2:-/var/backups/site}"
STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
mkdir -p "$OUT"
case "${DATABASE_URL:-}" in
  postgres://*|postgresql://*)
    DB="$OUT/database-$STAMP.dump"
    pg_dump --format=custom --no-owner --file "$DB" "$DATABASE_URL" ;;
  *)
    # Online backup: safe while the site is running (WAL mode).
    DB="$OUT/database-$STAMP.sqlite"
    sqlite3 "$DATA/database.sqlite" ".backup '$DB'" ;;
esac
tar -C "$DATA" -czf "$OUT/media-$STAMP.tar.gz" media
[[ -f "$DATA/app.key" ]] && install -m 0600 "$DATA/app.key" "$OUT/app.key"
# Keep 14 local copies.
shopt -s nullglob
old() { ls -1t "$@" | tail -n +15 | xargs -r rm -f; }
databases=("$OUT"/database-*.sqlite "$OUT"/database-*.dump)
media=("$OUT"/media-*.tar.gz)
[[ ${#databases[@]} -eq 0 ]] || old "${databases[@]}"
[[ ${#media[@]} -eq 0 ]] || old "${media[@]}"
echo "backup: $DB"
