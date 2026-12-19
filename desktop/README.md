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

## Windows installer

`windows/installer/` builds a per-user Inno Setup installer that bundles the app, the scanner from the same release and the Visual C++ runtime. The release workflow builds and tests it; see [docs/desktop-windows-installer.md](../docs/desktop-windows-installer.md) for install, checksum, signing status (#28) and the offline test.

At startup the app runs the bundled `codecensus version` and compares it with `--dart-define=CODECENSUS_VERSION=<version>`, which release builds set. A missing or different scanner shows the missing-scanner screen. Local builds leave the define empty and accept any working scanner.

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

The cancel tests need a folder that keeps the scanner busy for several seconds. `tool/make_large_fixture.sh` makes one (150 copies of `fixtures/`, about 47k files) and prints its path; pass it as `--dart-define=LARGE_DIR=...`. They check a rising `done/total` count, that cancelling or closing the window leaves no scanner process, that a retry completes and that an earlier report in another folder is byte-identical. Process checks use `pgrep` on macOS and `tasklist` on Windows; the Windows path is not run in CI yet.

## Design notes

- `lib/scan/scanner_process.dart` is the only place that starts the scanner: `Process.start` with an absolute path, an argument list, `runInShell: false`, no PATH lookup. It drains stdout and stderr until exit.
- Progress: `lib/scan/scan_progress.dart` parses stderr lines `progress: <done>/<total> files scanned` (with the optional `root 1/2:` prefix) into `ScanProgress`, `ProgressUnknown` or `ProgressCounted`. Any other line is ignored. Only the process exit decides the outcome. The spinner always shows, so a scan whose lines stop still looks alive.
- Cancel: `ScanController.cancel()` moves `scanning` to `cancelling`, completes the `ScanControl.cancelled` future, and `ScannerProcess` kills the child (SIGKILL after 5 s), awaits its exit and returns `ScanCancelled`. The state then becomes `cancelled`; a cancelled run is never a result, even if the scanner finished first. Closing the window runs the same cancel before the app exits (`AppLifecycleListener.onExitRequested`).
- After a cancel `lib/scan/unfinished_run.dart` removes the CLI's half-written `.codecensus-report.tmp-<hex>` files (the CLI's name since #55). A run folder with no report is removed; one that already holds a report gets `codecensus-incomplete.txt`. Each scan has its own folder, so earlier runs are never touched.
- `lib/scan/report_summary.dart` parses the report with `Isolate.run`, off the UI isolate.
- The summary (`lib/ui/summary_view.dart`) shows the report's counts and reasons as facts: first-party languages in a table, generated and vendored files as their own totals (the report has no per-language split for them), omissions grouped by reason. It shows no percentage and no score (spec #1).
- `lib/ui/omission_reasons.dart` is the single table from a `skipped` or `failed` reason key to its Japanese text. An unknown key shows itself with a generic explanation. A test compares the table with `SkipReason` and `FailureKind` in `schema/codecensus-report.schema.json`.
- Exit code 3 (report written, partial coverage) counts as a finished scan, so the summary can show why files were left out. Only a failure with no report is an error.
- "Open report" and "open folder" go through `url_launcher` with a `file:` URI, so the OS opens them. No WebView and no shell string.
- `test/data/*.json` are real reports cut down to what the summary reads. `tool/gen_summary_reports.sh` regenerates them.
- `lib/scan/scan_controller.dart` holds the screen state as a sealed type: idle, folderChosen, scanning, succeeded or failed.
- Strings are in `lib/l10n/app_ja.arb`. `flutter gen-l10n` writes the Dart files next to it; they are committed.
- The macOS App Sandbox is off. A sandboxed child process cannot read arbitrary user folders, and the app is distributed outside the App Store. Signing and notarization are tracked in #28.
- Each scan writes to a new folder under the system temp directory. Choosing and showing the output location is a later ticket under #61.
