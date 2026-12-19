#!/bin/bash
# Checks that the macOS runner's menu follows the app language (#70): every
# title in macos/Runner/Base.lproj/MainMenu.xib has a Japanese text, English
# gives back the original wording, and switching back and forth is stable.
# Compiles macos/Runner/MenuLanguage.swift with tool/menu_language_check/main.swift
# and runs it. macOS only.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/menu-language-check.XXXXXX")
trap 'rm -rf "$work"' EXIT

swiftc -o "$work/check" "$here/../macos/Runner/MenuLanguage.swift" "$here/menu_language_check/main.swift"
"$work/check" "$here/../macos/Runner/Base.lproj/MainMenu.xib"
