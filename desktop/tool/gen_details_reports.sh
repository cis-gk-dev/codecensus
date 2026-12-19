#!/bin/sh
# Regenerates desktop/test/data/details/*.json: complete, unmodified scanner
# reports of three fixtures at each privacy level, for the details view tests.
# Needs `cargo build` at the repo root; set CODECENSUS to use another binary.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
data="$here/../test/data/details"
scanner="${CODECENSUS:-$root/target/debug/codecensus}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$data"
for fixture in touchpoints-java maven-springboot secrets-planted; do
  for privacy in aggregate hashed plain; do
    "$scanner" scan "$root/fixtures/$fixture" --privacy "$privacy" --confirm-plain \
      --out "$work/$fixture-$privacy" >/dev/null 2>&1
    cp "$work/$fixture-$privacy/codecensus-report.json" "$data/$fixture-$privacy.json"
  done
done
