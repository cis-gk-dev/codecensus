#!/bin/sh
# Prints the path of a folder with many files, for tests that need a scan
# that is still running after a few seconds: `copies` copies of fixtures/.
# Usage: tool/make_large_fixture.sh [copies]   (default 150, about 47k files)
set -eu
copies="${1:-150}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
dest="${TMPDIR:-/tmp}/codecensus-large-fixture-$copies"
if [ ! -d "$dest" ]; then
  mkdir -p "$dest.tmp"
  i=1
  while [ "$i" -le "$copies" ]; do
    cp -R "$root/fixtures" "$dest.tmp/copy-$i"
    i=$((i + 1))
  done
  mv "$dest.tmp" "$dest"
fi
echo "$dest"
