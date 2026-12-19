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

## macOS app

The release workflow builds a universal `.dmg` with the app and the scanner from the same release, and tests it with outbound traffic blocked. Release builds run in the App Sandbox. See [docs/desktop-macos-bundle.md](../docs/desktop-macos-bundle.md) for install, how to open an unsigned app, the sandbox result, signing status (#28) and what a human still checks.

`tool/bundle_scanner_macos.sh` signs the copied scanner with `macos/Runner/Scanner.entitlements` (sandbox and inherit) when the app's own entitlements turn the sandbox on, which only the Release build does. A scanner signed that way starts only as a child of the sandboxed app. `tool/package_macos_dmg.sh` and `tool/test_macos_bundle.sh` make and test the disk image.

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

The integration test runs the app with the scanner inside the built bundle and compares what the screen shows with the CLI's report. A second group runs the real scanner into exit 1 (plain privacy without `--confirm-plain`, a foreign file in an output folder inside the input, an unwritable output folder), exit 2 (an input argument clap reads as a flag) and exit 3 (an unreadable folder). It needs a POSIX file system and is not run in CI. `--dart-define=HOLD_SCREEN_SECONDS=30` keeps the screen open at the end of those tests for a window capture. `integration_test/details_app_test.dart` does the same for the details view (pass `--dart-define=FIXTURE_DIR` and `CLI_REPORT` for a fixture such as `fixtures/maven-springboot`), and `integration_test/details_test.dart` measures the details view on a large report. Run these two files by name: `flutter test integration_test` runs every file in the folder.

The cancel tests need a folder that keeps the scanner busy for several seconds. `tool/make_large_fixture.sh` makes one (150 copies of `fixtures/`, about 47k files) and prints its path; pass it as `--dart-define=LARGE_DIR=...`. They check a rising `done/total` count, that cancelling or closing the window leaves no scanner process, that a retry completes and that an earlier report in another folder is byte-identical. Process checks use `pgrep` on macOS and `tasklist` on Windows; the Windows path is not run in CI yet.

## Design notes

- `lib/scan/scanner_process.dart` is the only place that starts the scanner: `Process.start` with an absolute path, an argument list, `runInShell: false`, no PATH lookup. It drains stdout and stderr until exit.
- Progress: `lib/scan/scan_progress.dart` parses stderr lines `progress: <done>/<total> files scanned` (with the optional `root 1/2:` prefix) into `ScanProgress`, `ProgressUnknown` or `ProgressCounted`. Any other line is ignored. Only the process exit decides the outcome. The spinner always shows, so a scan whose lines stop still looks alive.
- Cancel: `ScanController.cancel()` moves `scanning` to `cancelling`, completes the `ScanControl.cancelled` future, and `ScannerProcess` kills the child (SIGKILL after 5 s), awaits its exit and returns `ScanCancelled`. The state then becomes `cancelled`; a cancelled run is never a result, even if the scanner finished first. Closing the window runs the same cancel before the app exits (`AppLifecycleListener.onExitRequested`).
- After a cancel `lib/scan/cancelled_run.dart` removes the CLI's half-written `.codecensus-report.tmp-<hex>` files (the CLI's name since #55). A run folder with no report is removed; one that already holds a report gets `codecensus-incomplete.txt`. Each scan has its own folder, so earlier runs are never touched.
- `lib/scan/report_summary.dart` parses the report with `Isolate.run`, off the UI isolate.
- The summary (`lib/ui/summary_view.dart`) shows the report's counts and reasons as facts: first-party languages in a table, generated and vendored files as their own totals (the report has no per-language split for them), omissions grouped by reason. It shows no percentage and no score (spec #1).
- `lib/ui/omission_reasons.dart` is the single table from a `skipped` or `failed` reason key to its Japanese text. An unknown key shows itself with a generic explanation. A test compares the table with `SkipReason` and `FailureKind` in `schema/codecensus-report.schema.json`.
- Exit code 3 (report written, partial coverage) counts as a finished scan, so the summary can show why files were left out. `Succeeded.partial` marks it, and `lib/ui/result_notice.dart` shows 「一部のファイルを分析できませんでした」 with the reasons from `coverage` and a retry when access rights are the likely cause. Only a failure with no report is an error.
- Failures (#66): `lib/scan/scan_failure.dart` has `ScanFailureKind`, the one list of ways a scan ends with no result, and `lib/ui/failure_responses.dart` maps each kind to its Japanese message, next step and buttons. The switch is exhaustive, so a new kind does not compile without a row. The CLI's codes (`src/main.rs`): 1 is any failure after argument parsing (for example `--privacy plain` without `--confirm-plain`, a refused or unwritable output folder, a missing input), 2 is only a clap usage error (offers a reset to defaults), 3 writes a report. A scanner that did not start, any other exit code and a signal kill (a negative code on POSIX) each have their own kind. User cancellation is not a failure.
- Report checks run before anything is shown (`readReportSummary`, `verifyPrivacy`): both report files must exist, `meta.schema_version` must have major version `supportedSchemaMajor` (0 now; a newer minor loads, any other major is "incompatible" before the shape is parsed), and `meta.privacy` must equal the level requested. Unknown fields are ignored; sections the summary does not read may be absent. A failed scan holds no summary, so nothing from an earlier scan can show.
- Raw stderr: `StderrTail` keeps the last 40 non-progress lines (500 characters each) in memory. They sit behind a collapsed 詳細 control with the exit code, and are never logged or written to a file.
- "Open report" and "open folder" go through `url_launcher` with a `file:` URI, so the OS opens them. No WebView and no shell string.
- `test/data/*.json` are real reports cut down to what the summary reads. `tool/gen_summary_reports.sh` regenerates them.
- The details view (`lib/ui/details_view.dart`, reached from the 詳細 toggle in `lib/ui/result_view.dart`) is for information security staff: the report's meta and settings, a privacy banner that is repeated above every table, searchable tables of `coverage.files`, dependencies, runtimes and touchpoints, secret counts, the limits of static analysis and a button for the HTML report. Values are the report's own keys and identifiers, shown verbatim; it shows no score, percentage or verdict. Touchpoint entries with no file and no evidence are left out.
- `lib/scan/report_details.dart` is the typed model, parsed from the real schema. `lib/scan/json_sections.dart` finds the byte range of each top-level member, so only `meta`, `coverage`, `dependencies`, `runtimes`, `touchpoints` and `secrets` are decoded; the `graph`, `metrics`, `tokens` and `inventory` sections, most of a large report, are skipped. A missing or mistyped field throws `FormatException`.
- `lib/scan/details_worker.dart` is a long-lived isolate that parses the report and answers searches with the indices of matching rows. The UI isolate holds the rows once and builds only the ones in view (`ListView.builder` with a fixed item extent).
- Secrets: `SecretCounts` reads `files_scanned`, `files_with_secrets`, `total` and each kind's `files` and `occurrences`. It has no field for a value, snippet or location, so a report that carried one still shows counts only. A test checks every value planted in `fixtures/secrets-planted` against all text on screen.
- Under `aggregate`, the empty per-file table is replaced by an explanation, the dependency list says its manifest column and non-public coordinates are not in the report, and the report's `by_visibility` counts are shown so the unlisted declarations are still counted.
- `test/data/details/*.json` are complete scanner reports of `touchpoints-java`, `maven-springboot` and `secrets-planted` at each privacy level. `tool/gen_details_reports.sh` regenerates them.
- Measured in the profile build on macOS (Apple M5), report of 145 MB with 103,290 coverage rows, 42,240 dependencies and 7,920 runtime targets (`flutter drive --driver=test_driver/integration_test.dart --target=integration_test/details_test.dart -d macos --profile --dart-define=DETAILS_DIR=<report folder>`): first frame with the loading indicator 14 ms, details visible 351 ms after the view is built, 0 of 900 frames over 16.7 ms while scrolling the coverage table, a search over all rows answered in 531 ms with 0 slow frames. The one slow frame (29.5 ms) is the one that builds the four tables when loading finishes. Parsing alone takes about 230 ms for the 145 MB report in an AOT build, against about 590 ms to decode all of it.
- `lib/scan/scan_controller.dart` holds the screen state as a sealed type: idle, folderChosen, scanning, cancelling, cancelled, succeeded or failed.
- Strings are in `lib/l10n/app_ja.arb`. `flutter gen-l10n` writes the Dart files next to it; they are committed.
- The macOS App Sandbox is on in Release builds and off in Debug and Profile builds (so `flutter run` and the integration test read any folder). The app may read only folders the user picks (`files.user-selected.read-only`), has no network entitlement, and the scanner inherits the app's sandbox. Signing and notarization are tracked in #28.
- Each scan writes to a new folder under the system temp directory. Choosing and showing the output location is a later ticket under #61.
