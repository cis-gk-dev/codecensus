#!/usr/bin/env bash
# Benchmark: wall time and peak RSS of one `codecensus scan`, no git involved.
#
#   scripts/bench.sh [LINES]            # synthetic corpus, default 5,000,000 lines
#   CORPUS=/path/to/tree scripts/bench.sh   # your own tree (no generation)
#
# The synthetic corpus comes from examples/gen_corpus.rs and is deterministic.
# Set WORK to an existing directory for temporary files. The script removes
# only the temporary subdirectory it creates.
# Prints one line: files, lines of code, wall seconds, peak RSS in MiB.
# See docs/benchmark.md for what the numbers mean.
set -euo pipefail

cd "$(dirname "$0")/.."
LINES="${1:-5000000}"
THREADS_ARGS=()
[[ -n "${THREADS:-}" ]] && THREADS_ARGS=(--threads "$THREADS")

work_dir="$(cd -- "${WORK:-${TMPDIR:-/tmp}}" && mktemp -d "$PWD/codecensus-bench.XXXXXXXX")"
trap 'rm -rf -- "$work_dir"' EXIT

cargo build --release --locked --bin codecensus --example gen_corpus 2>&1 | tail -1

CORPUS="${CORPUS:-}"
if [[ -z "$CORPUS" ]]; then
  CORPUS="$work_dir/corpus"
  target/release/examples/gen_corpus "$CORPUS" "$LINES"
fi

if [[ "$(uname)" == "Darwin" ]]; then
  TIME=(/usr/bin/time -l)
else
  TIME=(/usr/bin/time -v)
fi

# `${arr[@]+...}` keeps an empty array legal under `set -u` on bash 3.2 (macOS).
"${TIME[@]}" target/release/codecensus scan "$CORPUS" --no-git --out "$work_dir/out" \
  ${THREADS_ARGS[@]+"${THREADS_ARGS[@]}"} 2> "$work_dir/time.txt" || {
  cat "$work_dir/time.txt" >&2
  exit 1
}

if [[ "$(uname)" == "Darwin" ]]; then
  wall=$(awk '/ real /{print $1}' "$work_dir/time.txt")
  rss_mib=$(awk '/maximum resident set size/{printf "%.0f", $1/1048576}' "$work_dir/time.txt")
else
  wall=$(awk -F': ' '/Elapsed \(wall clock\)/{n=split($2,a,":"); s=0; for(i=1;i<=n;i++) s=s*60+a[i]; print s}' "$work_dir/time.txt")
  rss_mib=$(awk -F': ' '/Maximum resident set size/{printf "%.0f", $2/1024}' "$work_dir/time.txt")
fi
files=$(grep -o '"files_total": [0-9]*' "$work_dir/out/codecensus-report.json" | head -1 | awk '{print $2}')
code=$(awk '/scanned .* files/' "$work_dir/time.txt" | sed -E 's/.*, ([0-9]+) lines of code.*/\1/')
echo "files=$files loc=$code wall_s=$wall peak_rss_mib=$rss_mib"
