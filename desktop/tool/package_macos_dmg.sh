#!/bin/sh
# Packs a built codecensus_desktop.app into a compressed disk image with an
# /Applications shortcut, so the user drags the app across. Usage:
#
#   package_macos_dmg.sh <path to .app> <output .dmg>
set -eu

app="${1:?usage: package_macos_dmg.sh <path to .app> <output .dmg>}"
dmg="${2:?usage: package_macos_dmg.sh <path to .app> <output .dmg>}"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
# ditto keeps the code signature, extended attributes and the framework symlinks.
ditto "$app" "$stage/$(basename "$app")"
ln -s /Applications "$stage/Applications"
rm -f "$dmg"
hdiutil create -quiet -volname codecensus -srcfolder "$stage" -fs HFS+ -format UDZO "$dmg"
