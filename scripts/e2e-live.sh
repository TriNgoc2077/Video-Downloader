#!/usr/bin/env bash
# End-to-end check against the real platforms (needs Internet + scripts/dev-setup.sh).
#
#   scripts/e2e-live.sh                 # all 6 samples of spikes/phase0/samples.txt
#   scripts/e2e-live.sh fb_reel ig_post # only these sample ids
#
# Starts its own release server on E2E_PORT (default 18080) with the rate
# limits raised (one script run from one IP would otherwise hit them), resolves
# every sample, downloads every offered format plus the ZIP, and checks the
# files: ffprobe for video/image/audio, `unzip -t` + Java ZipInputStream for
# ZIPs, one `Range` request for a direct video.
#
# Never prints download links or tokens (they contain signed CDN URLs/cookies).
# Downloads go to a temporary directory that is deleted at the end
# (E2E_KEEP=1 keeps it).
#
# E2E_WRAP="strace -f -o trace.txt -e trace=…" runs the server under that
# command (used for E3: "the server writes no media file").
#
# Exit code: 0 when every selected sample passed and, on a full run, every
# category (video, video_hd, image, audio, zip) passed at least once.

set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PORT="${E2E_PORT:-18080}"
BASE="http://127.0.0.1:${PORT}"
BIN="${ROOT}/target/release/pastego"
SAMPLES="${ROOT}/spikes/phase0/samples.txt"
WORK="$(mktemp -d)"
SERVER_PID=""

for tool in curl jq ffprobe unzip java; do
  command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 2; }
done
[[ -x "$BIN" ]] || { echo "build first: cargo build --release" >&2; exit 2; }

cleanup() {
  if [[ -n "$SERVER_PID" ]]; then
    # With E2E_WRAP the server is a child of the wrapper, and `strace -o FILE
    # PROG` ignores SIGTERM: stop the server itself, the wrapper then exits.
    pkill -TERM -P "$SERVER_PID" 2>/dev/null
    kill "$SERVER_PID" 2>/dev/null
    wait "$SERVER_PID" 2>/dev/null
  fi
  if [[ "${E2E_KEEP:-0}" == "1" ]]; then
    echo "files kept in $WORK"
  else
    rm -rf "$WORK"
  fi
}
trap cleanup EXIT

# --- start the server ---------------------------------------------------------
read -ra WRAP <<<"${E2E_WRAP:-}"
(
  cd "$ROOT" || exit 1 # .env (tool paths) is read from the working directory
  export BIND_ADDR="127.0.0.1:${PORT}" \
    RATE_LIMIT_RESOLVE_PER_MIN=1000 RATE_LIMIT_RESOLVE_BURST=1000 MAX_STREAMS_PER_IP=100
  exec "${WRAP[@]}" "$BIN"
) >"$WORK/server.log" 2>&1 &
SERVER_PID=$!

for _ in $(seq 60); do
  curl -sf -o /dev/null "$BASE/readyz" && break
  sleep 0.5
done
if ! curl -sf -o /dev/null "$BASE/readyz"; then
  echo "server not ready:" >&2
  curl -s "$BASE/readyz" >&2
  tail -20 "$WORK/server.log" >&2
  exit 2
fi

# --- helpers ------------------------------------------------------------------
declare -A CATEGORY_OK=()
FAILED_SAMPLES=()

row() { printf '%-9s %-5s %-6s %-16s %-9s %4s %10s %7s  %s\n' "$@"; }

# Stream types ffprobe sees in a file, e.g. "audio,video".
streams() {
  ffprobe -v error -show_entries stream=codec_type -of csv=p=0 "$1" 2>/dev/null |
    sort -u | paste -sd, -
}

# Check one downloaded file. Prints "<category> <result>".
check_file() {
  local kind="$1" has_audio="$2" file="$3" headers="$4"
  local found category
  found="$(streams "$file")"
  case "$kind" in
    video)
      # The HD option is ffmpeg-muxed: no Range support.
      if grep -qi '^accept-ranges: none' "$headers"; then category=video_hd; else category=video; fi
      if [[ "$found" != *video* ]]; then echo "$category FAIL(no video stream)"; return; fi
      if [[ "$has_audio" == "true" && "$found" != *audio* ]]; then
        echo "$category FAIL(no audio stream)"; return
      fi
      echo "$category OK(${found})" ;;
    image)
      [[ "$found" == *video* ]] && echo "image OK" || echo "image FAIL(unreadable)" ;;
    audio)
      [[ "$found" == *audio* ]] && echo "audio OK" || echo "audio FAIL(no audio stream)" ;;
    *) echo "$kind FAIL(unknown kind)" ;;
  esac
}

# GET $1 into $2 (headers into $3). Prints "<http code> <bytes> <seconds>".
fetch() {
  curl -s -D "$3" -o "$2" -w '%{http_code} %{size_download} %{time_total}' "${BASE}$1"
}

error_code() { jq -r '.error.code // "?"' "$1" 2>/dev/null || echo "?"; }

secs() { printf "%.1fs" "$1"; }

human() { numfmt --to=iec --suffix=B "$1" 2>/dev/null || echo "$1"; }

# --- run ------------------------------------------------------------------------
row SAMPLE ITEM KIND LABEL CATEGORY HTTP SIZE TIME RESULT
while IFS='|' read -r id _platform _kind url; do
  id="$(echo "$id" | xargs)"
  url="$(echo "$url" | xargs)"
  [[ -z "$id" || "$id" == \#* ]] && continue
  if [[ $# -gt 0 && ! " $* " == *" $id "* ]]; then continue; fi

  dir="$WORK/$id"
  mkdir -p "$dir"
  sample_ok=1

  start=$(date +%s.%N)
  code=$(curl -s -o "$dir/resolve.json" -w '%{http_code}' -X POST "$BASE/api/resolve" \
    -H 'content-type: application/json' --data "$(jq -n --arg u "$url" '{url: $u}')")
  took=$(printf '%.1fs' "$(echo "$(date +%s.%N) - $start" | bc)")
  if [[ "$code" != "200" ]]; then
    row "$id" - resolve - - "$code" - "$took" "FAIL($(error_code "$dir/resolve.json"))"
    FAILED_SAMPLES+=("$id")
    continue
  fi
  row "$id" - resolve - - "$code" - "$took" "OK($(jq '.items | length' "$dir/resolve.json") items)"

  range_done=0
  n=0
  while IFS=$'\t' read -r index kind label ext has_audio link; do
    n=$((n + 1))
    file="$dir/$n.$ext"
    read -r http size time < <(fetch "$link" "$file" "$file.headers")
    if [[ "$http" != "200" ]]; then
      row "$id" "$index" "$kind" "$label" - "$http" - "$(secs "$time")" "FAIL($(error_code "$file"))"
      sample_ok=0
      continue
    fi
    read -r category result < <(check_file "$kind" "$has_audio" "$file" "$file.headers")
    row "$id" "$index" "$kind" "$label" "$category" "$http" "$(human "$size")" "$(secs "$time")" "$result"
    if [[ "$result" == OK* ]]; then CATEGORY_OK[$category]=1; else sample_ok=0; fi

    # E5: resume a direct video from byte 1 000 000.
    if [[ "$category" == video && $range_done == 0 && $size -gt 1000000 ]]; then
      range_done=1
      read -r rhttp rsize rtime < <(curl -s -r 1000000- -o "$file.part" \
        -w '%{http_code} %{size_download} %{time_total}' "${BASE}${link}")
      expected=$((size - 1000000))
      if [[ "$rhttp" == "206" && "$rsize" == "$expected" ]] && cmp -s -i 1000000:0 "$file" "$file.part"; then
        rresult="OK(206, ${rsize} bytes = rest of file)"
      else
        rresult="FAIL(http $rhttp, $rsize bytes, expected $expected)"
        sample_ok=0
      fi
      row "$id" "$index" "$kind" "Range 1000000-" range "$rhttp" "$(human "$rsize")" "$(secs "$rtime")" "$rresult"
    fi
  done < <(jq -r '.items[] | .index as $i | .kind as $k | .formats[] |
                  [$i, $k, .label, .ext, .has_audio, .download_url] | @tsv' "$dir/resolve.json")

  # "Download all"
  zip_link="$(jq -r '.zip_url // empty' "$dir/resolve.json")"
  if [[ -n "$zip_link" ]]; then
    file="$dir/all.zip"
    read -r http size time < <(fetch "$zip_link" "$file" "$file.headers")
    items=$(jq '.items | length' "$dir/resolve.json")
    if [[ "$http" != "200" ]]; then
      result="FAIL($(error_code "$file"))"
    elif ! unzip -tq "$file" >/dev/null 2>&1; then
      result="FAIL(unzip -t)"
    else
      java_out="$(java "$ROOT/tests/support/ZipStreamCheck.java" <"$file" 2>&1)"
      if [[ "$java_out" == "entries=$items" ]]; then
        result="OK(${items} files, unzip -t + ZipInputStream)"
      else
        result="FAIL(java: $java_out)"
      fi
    fi
    row "$id" all zip "$(jq -r '.title // "-" | .[0:16]' "$dir/resolve.json")" zip "$http" "$(human "${size:-0}")" "$(secs "$time")" "$result"
    if [[ "$result" == OK* ]]; then CATEGORY_OK[zip]=1; else sample_ok=0; fi
  fi

  [[ $sample_ok == 1 ]] || FAILED_SAMPLES+=("$id")
done <"$SAMPLES"

# --- summary --------------------------------------------------------------------
echo
status=0
if [[ ${#FAILED_SAMPLES[@]} -gt 0 ]]; then
  echo "failed samples: ${FAILED_SAMPLES[*]}"
  echo "server errors (details are tool output, never tokens):"
  sed 's/\x1b\[[0-9;]*m//g' "$WORK/server.log" | grep -E ' (ERROR|WARN) ' | grep -v TOKEN_KEY | cut -c1-600
  status=1
else
  echo "all selected samples passed"
fi
if [[ $# -eq 0 ]]; then
  for category in video video_hd image audio zip; do
    if [[ -n "${CATEGORY_OK[$category]:-}" ]]; then
      echo "  ✓ $category"
    else
      echo "  ✗ $category (never passed)"
      status=1
    fi
  done
fi
exit $status
