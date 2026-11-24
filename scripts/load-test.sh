#!/usr/bin/env bash
# E4: memory with 20 simultaneous downloads (needs Internet + a release build).
#
#   scripts/load-test.sh                       # FB reel sample, 20 streams, 3 rounds
#   LOAD_RATE=1M scripts/load-test.sh          # each client reads at most 1 MB/s
#   LOAD_URL=https://… LOAD_STREAMS=20 LOAD_ROUNDS=3 scripts/load-test.sh
#
# Starts its own release server (port LOAD_PORT, default 18081) with the limits
# raised (all 20 clients come from 127.0.0.1), resolves the link once, takes the
# default (direct, non-muxed) format and downloads it LOAD_STREAMS times at
# once, LOAD_ROUNDS times. Samples the server's VmRSS from /proc every 0.5 s
# and prints the peak of each round, plus start/end of every client so the
# overlap can be checked. Never prints download links or tokens.

set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PORT="${LOAD_PORT:-18081}"
BASE="http://127.0.0.1:${PORT}"
BIN="${ROOT}/target/release/pastego"
URL="${LOAD_URL:-https://www.facebook.com/reel/873327428427497/}"
STREAMS="${LOAD_STREAMS:-20}"
ROUNDS="${LOAD_ROUNDS:-3}"
RATE="${LOAD_RATE:-}"
WORK="$(mktemp -d)"
SERVER_PID=""
SAMPLER_PID=""

[[ -x "$BIN" ]] || { echo "build first: cargo build --release" >&2; exit 2; }

cleanup() {
  [[ -n "$SAMPLER_PID" ]] && kill "$SAMPLER_PID" 2>/dev/null
  if [[ -n "$SERVER_PID" ]]; then
    kill "$SERVER_PID" 2>/dev/null
    wait "$SERVER_PID" 2>/dev/null
  fi
  rm -rf "$WORK"
}
trap cleanup EXIT

(
  cd "$ROOT" || exit 1
  export BIND_ADDR="127.0.0.1:${PORT}" RATE_LIMIT_RESOLVE_PER_MIN=1000 \
    RATE_LIMIT_RESOLVE_BURST=1000 MAX_STREAMS_PER_IP=1000
  exec "$BIN"
) >"$WORK/server.log" 2>&1 &
SERVER_PID=$!

for _ in $(seq 60); do
  curl -sf -o /dev/null "$BASE/readyz" && break
  sleep 0.5
done
curl -sf -o /dev/null "$BASE/readyz" || { echo "server not ready" >&2; tail "$WORK/server.log" >&2; exit 2; }

rss_kb() { awk '/^VmRSS:/ {print $2}' "/proc/$SERVER_PID/status" 2>/dev/null; }
now() { date +%s.%N; }

# --- resolve once, pick the default format ------------------------------------
code=$(curl -s -o "$WORK/resolve.json" -w '%{http_code}' -X POST "$BASE/api/resolve" \
  -H 'content-type: application/json' --data "$(jq -n --arg u "$URL" '{url: $u}')")
if [[ "$code" != "200" ]]; then
  echo "resolve failed: HTTP $code $(jq -c '.error' "$WORK/resolve.json" 2>/dev/null)" >&2
  exit 1
fi
LINK="$(jq -r '.items[0].formats[0].download_url' "$WORK/resolve.json")"
LABEL="$(jq -r '.items[0].formats[0].label' "$WORK/resolve.json")"

# A direct format answers a 1-byte Range with 206 and tells the total size.
probe=$(curl -s -r 0-0 -D - -o /dev/null --max-time 15 "${BASE}${LINK}")
if ! grep -q '^HTTP/[0-9.]* 206' <<<"$probe"; then
  echo "default format is not a direct download (no 206); pick another link" >&2
  exit 1
fi
SIZE=$(grep -i '^content-range:' <<<"$probe" | sed 's/.*\///' | tr -d '\r')
echo "file: ${LABEL}, $(numfmt --to=iec --suffix=B "$SIZE"), ${STREAMS} streams x ${ROUNDS} rounds${RATE:+, each limited to ${RATE}/s}"
echo "server RSS idle after resolve: $(rss_kb) kB"

# --- sampler ------------------------------------------------------------------
echo idle >"$WORK/phase"
(
  while kill -0 "$SERVER_PID" 2>/dev/null; do
    echo "$(cat "$WORK/phase") $(rss_kb)"
    sleep 0.5
  done
) >"$WORK/rss.txt" &
SAMPLER_PID=$!

# --- rounds ---------------------------------------------------------------------
limit=()
[[ -n "$RATE" ]] && limit=(--limit-rate "$RATE")
t0=$(now)
status=0
for round in $(seq "$ROUNDS"); do
  echo "round$round" >"$WORK/phase"
  clients=()
  for i in $(seq "$STREAMS"); do
    (
      start=$(now)
      out=$(curl -s "${limit[@]}" -o /dev/null -w '%{http_code} %{size_download}' "${BASE}${LINK}")
      echo "$i $start $(now) $out"
    ) >"$WORK/round$round.$i" &
    clients+=($!)
  done
  wait "${clients[@]}"
  echo idle >"$WORK/phase"
  sleep 2 # let the server settle; these samples show the level between rounds

  cat "$WORK"/round"$round".* >"$WORK/round$round.txt"
  ok=$(awk -v size="$SIZE" '$4 == 200 && $5 == size' "$WORK/round$round.txt" | wc -l)
  # All clients overlap when the last one started before the first one ended.
  read -r first_start last_start first_end last_end < <(awk -v t0="$t0" '
    NR == 1 {fs = ls = $2; fe = le = $3}
    {if ($2 < fs) fs = $2; if ($2 > ls) ls = $2; if ($3 < fe) fe = $3; if ($3 > le) le = $3}
    END {printf "%.1f %.1f %.1f %.1f\n", fs - t0, ls - t0, fe - t0, le - t0}' "$WORK/round$round.txt")
  peak=$(awk -v p="round$round" '$1 == p && $2 > m {m = $2} END {print m + 0}' "$WORK/rss.txt")
  overlap=$([[ $(echo "$last_start < $first_end" | bc) == 1 ]] && echo yes || echo NO)
  printf 'round %d: %d/%d complete, starts %s–%ss, ends %s–%ss, all overlapping: %s, peak RSS %d kB\n' \
    "$round" "$ok" "$STREAMS" "$first_start" "$last_start" "$first_end" "$last_end" "$overlap" "$peak"
  [[ "$ok" == "$STREAMS" ]] || status=1
done
echo "server RSS idle after all rounds: $(rss_kb) kB"
exit $status
