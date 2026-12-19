#!/bin/bash
# Checks that the macOS runner removes the folder the system open panel
# remembers in the app's preferences (#64). Compiles macos/Runner/PanelState.swift
# with tool/panel_state_check/main.swift and runs it. macOS only.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/panel-state-check.XXXXXX")
trap 'rm -rf "$work"' EXIT

swiftc -o "$work/check" "$here/../macos/Runner/PanelState.swift" "$here/panel_state_check/main.swift"
"$work/check"
