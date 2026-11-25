#!/usr/bin/env bash
# Put a release server on a temporary public HTTPS address, to test on a real
# phone (phase-2-plan §5.5). Phones need HTTPS for the service worker, PWA
# install, Share Target, clipboard and Web Share: http://192.168.x.x is not
# enough.
#
#   scripts/phone-tunnel.sh            # Ctrl+C stops both server and tunnel
#
# The URL (https://<random>.trycloudflare.com) is public while this runs:
# anyone with it can use the server. Rate limits stay on. Stop it after testing.
#
# Needs: cloudflared (https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/)
set -euo pipefail
cd "$(dirname "$0")/.."

PORT=${PORT:-8085}
command -v cloudflared >/dev/null || { echo "cloudflared not found (see the link at the top of this script)" >&2; exit 1; }

cargo build --release --quiet

# Links must survive a server restart during a test session: use .env's key,
# or make one for this run (kept in memory only, never written to disk).
if [ -z "${TOKEN_KEY:-}" ] && ! grep -qE '^TOKEN_KEY=.+' .env 2>/dev/null; then
  TOKEN_KEY=$(openssl rand -base64 32)
  export TOKEN_KEY
  echo "TOKEN_KEY: temporary key for this run"
fi

log=$(mktemp -d)
cleanup() {
  trap - EXIT INT TERM
  kill "${tunnel:-}" "${server:-}" 2>/dev/null || true
  pkill -P $$ 2>/dev/null || true # the log pipe
  wait 2>/dev/null || true
  rm -rf "$log"
}
trap cleanup EXIT INT TERM

# cloudflared connects from 127.0.0.1 (a trusted proxy by default) and sends
# X-Forwarded-For, so limits apply to the phone's own address. The trace line
# "client identified" lets you check that once: LOG_CLIENT_IP writes the real
# addresses instead of the usual hash (debugging only, never in production).
BIND_ADDR=127.0.0.1:$PORT RUST_LOG="${RUST_LOG:-info,pastego::limits=trace}" LOG_CLIENT_IP=1 \
  ./target/release/pastego >"$log/server.log" 2>&1 &
server=$!
for _ in $(seq 1 50); do
  curl -fs "http://127.0.0.1:$PORT/healthz" >/dev/null && break
  sleep 0.2
done

cloudflared tunnel --no-autoupdate --url "http://127.0.0.1:$PORT" >"$log/tunnel.log" 2>&1 &
tunnel=$!
url=""
for _ in $(seq 1 60); do
  url=$(grep -oE 'https://[a-z0-9-]+\.trycloudflare\.com' "$log/tunnel.log" | head -1 || true)
  [ -n "$url" ] && break
  sleep 0.5
done
[ -n "$url" ] || { echo "no tunnel URL; cloudflared said:" >&2; tail -20 "$log/tunnel.log" >&2; exit 1; }

echo
echo "  Open on the phone:  $url"
echo "  Checklist:          docs/phases/phase-2-plan.md §5.5"
echo
echo "Server log follows (client = the IP the limits see; it should be the phone's, not 127.0.0.1)."
echo
# (Hides the script's own local health checks: peer and client both 127.0.0.1.)
# In the background + `wait`: bash runs the cleanup trap as soon as a signal
# arrives (it would not while a foreground `tail -f` is running).
tail -f "$log/server.log" | grep --line-buffered -vE 'client identified.*127\.0\.0\.1.*client.*127\.0\.0\.1' &
wait $!
