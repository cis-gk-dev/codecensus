# codecensus desktop

A Japanese-first, offline Flutter desktop app over the `codecensus` Rust CLI (epic #61). The user picks a folder, presses 分析を開始, and the app runs the bundled scanner, reads `codecensus-report.json` and shows its totals.

The owner accepted the GUI scope widening that #1 excluded: [decision](https://github.com/rafazafar/codecensus/issues/1#issuecomment-7855263704). The Rust CLI stays available for automation, and #1's collection and privacy rules still apply.

## Build and run

The app bundles the scanner from this repository's Cargo build. Build the scanner first, then the app. `cargo build` and the Rust CI do not depend on `desktop/`.

```sh
cargo build                 # repository root; use --release for Profile and Release builds
cd desktop
flutter build macos --debug
flutter build windows --debug   # Windows only
```

Where the scanner lands, and where the app looks for it (`bundledScannerPath`, resolved from `Platform.resolvedExecutable`):

| OS | Scanner path |
| --- | --- |
| macOS | `codecensus_desktop.app/Contents/Helpers/codecensus`, copied by the Xcode build phase `tool/bundle_scanner_macos.sh` |
| Windows | `codecensus.exe` beside `codecensus_desktop.exe`, installed by `windows/CMakeLists.txt` |

## Test

```sh
flutter test                                    # adapter, parsing and widget tests, any OS
OUT=$(mktemp -d)
(cd .. && cargo run -- scan fixtures/mixed-small --out "$OUT")
flutter test integration_test -d macos \
  --dart-define=FIXTURE_DIR="$PWD/../fixtures/mixed-small" \
  --dart-define=CLI_REPORT="$OUT/codecensus-report.json"
```

The integration test runs the app with the scanner inside the built bundle and compares what the screen shows with the CLI's report.

## Design notes

- `lib/scan/scanner_process.dart` is the only place that starts the scanner: `Process.start` with an absolute path, an argument list, `runInShell: false`, no PATH lookup. It drains stdout and stderr until exit.
- `lib/scan/report_summary.dart` parses the report with `Isolate.run`, off the UI isolate.
- `lib/scan/scan_controller.dart` holds the screen state as a sealed type: idle, folderChosen, scanning, succeeded or failed.
- Strings are in `lib/l10n/app_ja.arb`. `flutter gen-l10n` writes the Dart files next to it; they are committed.
- The macOS App Sandbox is off. A sandboxed child process cannot read arbitrary user folders, and the app is distributed outside the App Store. Signing and notarization are tracked in #28.
- Each scan writes to a new folder under the system temp directory. Choosing and showing the output location is a later ticket under #61.
