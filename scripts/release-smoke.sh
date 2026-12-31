#!/usr/bin/env bash
# Start a release binary with an isolated data directory and check its basic endpoints.
set -euo pipefail

BIN="${1:?usage: scripts/release-smoke.sh <binary> [port]}"
PORT="${2:-18700}"
case "$BIN" in
  /*) ;;
  *) BIN="$PWD/$BIN" ;;
esac

DATA="$(mktemp -d)"
PID=""
cleanup() {
  status=$?
  if [[ -n "$PID" ]]; then
    kill "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
  fi
  if [[ "$status" != 0 && -f "$DATA/server.log" ]]; then
    echo '--- server log'
    tail -n 40 "$DATA/server.log"
  fi
  rm -rf "$DATA"
  exit "$status"
}
trap cleanup EXIT

export APP_ENV=local
export APP_URL="http://localhost:$PORT"
export APP_DATA_DIR="$DATA"
export SERVER_HOST=127.0.0.1
export SERVER_PORT="$PORT"
unset DATABASE_URL
export DB_CONNECTION=sqlite

cd "$DATA"
"$BIN" migrate
"$BIN" seed
"$BIN" serve >"$DATA/server.log" 2>&1 &
PID=$!

for _ in $(seq 1 100); do
  if curl -fsS "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1; then
    break
  fi
  if ! kill -0 "$PID" 2>/dev/null; then
    echo 'server exited before becoming healthy' >&2
    exit 1
  fi
  sleep 0.2
done

check() {
  local expected="$1" path="$2" code
  code="$(curl -sS -H "Host: localhost:$PORT" -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT$path")"
  if [[ "$code" != "$expected" ]]; then
    echo "FAIL $path -> $code (want $expected)" >&2
    exit 1
  fi
  echo "ok   $code $path"
}

check 200 /healthz
check 200 /api/v1/entity/status
check 404 /definitely-missing
echo 'Release smoke test passed.'
