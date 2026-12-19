#!/bin/sh
# Xcode build phase: copies the cargo-built `codecensus` into the app bundle at
# Contents/Helpers/codecensus, where the app looks for it (see
# bundledScannerPath in lib/scan/scanner_process.dart).
#
# Build the scanner first, at the repository root: `cargo build` for Debug
# builds, `cargo build --release` for Profile and Release builds. Set
# CODECENSUS_SCANNER to use a binary from somewhere else.
set -eu

case "$CONFIGURATION" in
  Debug*) profile=debug; hint="cargo build" ;;
  *) profile=release; hint="cargo build --release" ;;
esac
source_binary="${CODECENSUS_SCANNER:-$SRCROOT/../../target/$profile/codecensus}"

if [ ! -x "$source_binary" ]; then
  echo "error: scanner not found at $source_binary. Run '$hint' at the repository root first." >&2
  exit 1
fi

helpers="$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH/Helpers"
mkdir -p "$helpers"
cp -f "$source_binary" "$helpers/codecensus"

# A sandboxed app can only start a child that carries the sandbox and inherit
# entitlements. An unsandboxed app must not sign the child that way, so follow
# the app's own entitlements file.
app_entitlements="$SRCROOT/${CODE_SIGN_ENTITLEMENTS:?}"
sandboxed=$(/usr/libexec/PlistBuddy -c "Print :com.apple.security.app-sandbox" "$app_entitlements" 2>/dev/null || echo false)
if [ "$sandboxed" = true ]; then
  codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" \
    --entitlements "$SRCROOT/Runner/Scanner.entitlements" "$helpers/codecensus"
fi
