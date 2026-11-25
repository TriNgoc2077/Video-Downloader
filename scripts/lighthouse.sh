#!/usr/bin/env bash
# Lighthouse, mobile profile, on a release build: RUNS runs per page, prints
# the median score of each category and what the page transferred.
# Phase 2 target (E4, E7): every score ≥ 95 and ≤ 60 KB for the home page.
#
#   scripts/lighthouse.sh                 # / and /huong-dan-cai-dat, 3 runs
#   RUNS=5 scripts/lighthouse.sh /        # one page, 5 runs
#
# Needs: Chrome, and `npm install` once in tests/ui (Lighthouse is pinned there).
set -euo pipefail
cd "$(dirname "$0")/.."

PORT=${PORT:-8093}
RUNS=${RUNS:-3}
PAGES=("$@")
[ ${#PAGES[@]} -eq 0 ] && PAGES=(/ /huong-dan-cai-dat)
LH=tests/ui/node_modules/.bin/lighthouse
[ -x "$LH" ] || { echo "run: (cd tests/ui && npm install)" >&2; exit 1; }

out=$(mktemp -d)
cargo build --release --quiet
BIND_ADDR=127.0.0.1:$PORT RUST_LOG=warn ./target/release/pastego >"$out/server.log" 2>&1 &
server=$!
trap 'kill $server 2>/dev/null; rm -rf "$out"' EXIT
for _ in $(seq 1 50); do
  curl -fs "http://127.0.0.1:$PORT/healthz" >/dev/null && break
  sleep 0.2
done

status=0
for page in "${PAGES[@]}"; do
  for run in $(seq 1 "$RUNS"); do
    "$LH" "http://127.0.0.1:$PORT$page" --quiet \
      --chrome-flags="--headless=new --no-first-run" \
      --only-categories=performance,accessibility,best-practices,seo \
      --output=json --output-path="$out/run-$run.json"
  done
  node - "$page" "$out" "$RUNS" <<'JS' || status=1
const [page, dir, runs] = process.argv.slice(2);
const reports = Array.from({ length: Number(runs) }, (_, i) => require(`${dir}/run-${i + 1}.json`));
const median = (xs) => xs.sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const cats = ['performance', 'accessibility', 'best-practices', 'seo'];
const scores = cats.map((c) => [c, median(reports.map((r) => Math.round(r.categories[c].score * 100)))]);
const bytes = median(reports.map((r) => r.audits['total-byte-weight'].numericValue));
const lcp = median(reports.map((r) => r.audits['largest-contentful-paint'].numericValue));
const cls = median(reports.map((r) => r.audits['cumulative-layout-shift'].numericValue));
console.log(`\n${page}  (median of ${runs})`);
for (const [c, s] of scores) console.log(`  ${c.padEnd(15)} ${s}${s < 95 ? '  ← below 95' : ''}`);
console.log(`  transferred     ${(bytes / 1024).toFixed(1)} KB`);
console.log(`  LCP ${Math.round(lcp)} ms, CLS ${cls.toFixed(3)}`);
// What cost points, from the last run.
const last = reports[reports.length - 1];
for (const c of cats) {
  for (const ref of last.categories[c].auditRefs) {
    const a = last.audits[ref.id];
    if (ref.weight > 0 && a.score !== null && a.score < 1) console.log(`    - [${c}] ${a.id}: ${a.title}`);
  }
}
process.exit(scores.every(([, s]) => s >= 95) ? 0 : 1);
JS
done
exit $status
