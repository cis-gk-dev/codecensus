#!/usr/bin/env bash
# Benchmark: wall time and peak RSS of one `codecensus scan`, no git involved.
#
#   scripts/bench.sh [LINES]            # synthetic corpus, default 5,000,000 lines
#   CORPUS=/path/to/tree scripts/bench.sh   # your own tree (no generation)
#
# The synthetic corpus comes from examples/gen_corpus.rs and is deterministic.
# Output goes to $WORK (default: a fresh temp dir), which is removed at the end.
# Prints one line: files, lines of code, wall seconds, peak RSS in MiB.
# See docs/benchmark.md for what the numbers mean.
set -euo pipefail

cd "$(dirname "$0")/.."
LINES="${1:-5000000}"
THREADS_ARGS=()
[[ -n "${THREADS:-}" ]] && THREADS_ARGS=(--threads "$THREADS")

WORK="${WORK:-$(mktemp -d)}"
trap 'rm -rf "$WORK"' EXIT

cargo build --release --locked --bin codecensus --example gen_corpus 2>&1 | tail -1

CORPUS="${CORPUS:-}"
if [[ -z "$CORPUS" ]]; then
  CORPUS="$WORK/corpus"
  target/release/examples/gen_corpus "$CORPUS" "$LINES"
fi

if [[ "$(uname)" == "Darwin" ]]; then
  TIME=(/usr/bin/time -l)
else
  TIME=(/usr/bin/time -v)
fi

# `${arr[@]+...}` keeps an empty array legal under `set -u` on bash 3.2 (macOS).
"${TIME[@]}" target/release/codecensus scan "$CORPUS" --out "$WORK/out" \
  ${THREADS_ARGS[@]+"${THREADS_ARGS[@]}"} 2> "$WORK/time.txt" || {
  cat "$WORK/time.txt" >&2
  exit 1
}

if [[ "$(uname)" == "Darwin" ]]; then
  wall=$(awk '/ real /{print $1}' "$WORK/time.txt")
  rss_mib=$(awk '/maximum resident set size/{printf "%.0f", $1/1048576}' "$WORK/time.txt")
else
  wall=$(awk -F': ' '/Elapsed \(wall clock\)/{n=split($2,a,":"); s=0; for(i=1;i<=n;i++) s=s*60+a[i]; print s}' "$WORK/time.txt")
  rss_mib=$(awk -F': ' '/Maximum resident set size/{printf "%.0f", $2/1024}' "$WORK/time.txt")
fi
files=$(grep -o '"files_total": [0-9]*' "$WORK/out/codecensus-report.json" | head -1 | awk '{print $2}')
code=$(awk '/scanned .* files/' "$WORK/time.txt" | sed -E 's/.*, ([0-9]+) lines of code.*/\1/')
echo "files=$files loc=$code wall_s=$wall peak_rss_mib=$rss_mib"
