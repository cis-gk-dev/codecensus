# codecensus desktop

A Japanese-first, offline Flutter desktop app over the `codecensus` Rust CLI (epic #61). The user picks a folder (picker or drag and drop), reads what the report will hold and where it is saved, presses 分析を開始, and the app runs the bundled scanner, reads `codecensus-report.json` and shows its totals.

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
| macOS | `Codecensus.app/Contents/Helpers/codecensus`, copied by the Xcode build phase `tool/bundle_scanner_macos.sh` |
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
flutter test integration_test/scan_test.dart -d macos \
  --dart-define=FIXTURE_DIR="$PWD/../fixtures/mixed-small" \
  --dart-define=CLI_REPORT="$OUT/codecensus-report.json"
```

The integration test runs the app with the scanner inside the built bundle and compares what the screen shows with the CLI's report. A second group runs the real scanner into exit 1 (plain privacy without `--confirm-plain`, a foreign file in an output folder inside the input, an unwritable output folder), exit 2 (an input argument clap reads as a flag) and exit 3 (an unreadable folder). It needs a POSIX file system and is not run in CI. `--dart-define=HOLD_SCREEN_SECONDS=30` keeps the screen open at the end of those tests for a window capture. `integration_test/details_app_test.dart` does the same for the details view (pass `--dart-define=FIXTURE_DIR` and `CLI_REPORT` for a fixture such as `fixtures/maven-springboot`), and `integration_test/details_test.dart` measures the details view on a large report. `integration_test/folder_input_test.dart` (same `FIXTURE_DIR` and `CLI_REPORT` defines) covers the folder step: a folder named `顧客資料/案件 A (検証)`, two scans into two folders, a drop through the `desktop_drop` channel, the refusals, and a grep of the app's support, cache and preferences files for the selected path.  `--dart-define=PAUSE_DIR=<folder>` makes it write a marker file per step and wait three seconds, for screenshots. Run each file by name, in its own `flutter test` call: `flutter test integration_test` runs every file in the folder, and a second app launch in the same call does not start.

The cancel tests need a folder that keeps the scanner busy for several seconds. `tool/make_large_fixture.sh` makes one (150 copies of `fixtures/`, about 47k files) and prints its path; pass it as `--dart-define=LARGE_DIR=...`. They check a rising `done/total` count, that cancelling or closing the window leaves no scanner process, that a retry completes and that an earlier report in another folder is byte-identical. Process checks use `pgrep` on macOS and `tasklist` on Windows; the Windows path is not run in CI yet.

## Design notes

- `lib/scan/scanner_process.dart` is the only place that starts the scanner: `Process.start` with an absolute path, an argument list, `runInShell: false`, no PATH lookup. It drains stdout and stderr until exit.
- Progress: `lib/scan/scan_progress.dart` parses stderr lines `progress: <done>/<total> files scanned` (with the optional `root 1/2:` prefix) into `ScanProgress`, `ProgressUnknown` or `ProgressCounted`. Any other line is ignored. Only the process exit decides the outcome. The spinner always shows, so a scan whose lines stop still looks alive.
- Cancel: `ScanController.cancel()` moves `scanning` to `cancelling`, completes the `ScanControl.cancelled` future, and `ScannerProcess` kills the child (SIGKILL after 5 s), awaits its exit and returns `ScanCancelled`. The state then becomes `cancelled`; a cancelled run is never a result, even if the scanner finished first. Closing the window runs the same cancel before the app exits (`AppLifecycleListener.onExitRequested`).
- After a cancel `lib/scan/unfinished_run.dart` removes the CLI's half-written `.codecensus-report.tmp-<hex>` files (the CLI's name since #55). A run folder with no report is removed; one that already holds a report gets `codecensus-incomplete.txt`. Each scan has its own folder, so earlier runs are never touched.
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
- `lib/scan/scan_controller.dart` holds the screen state as a sealed type: idle, folderChosen, scanning, cancelling, cancelled, succeeded, failed or refused. Refused means the checks before the scanner failed and it never started.
- Strings are in `lib/l10n/app_ja.arb`. `flutter gen-l10n` writes the Dart files next to it; they are committed.
- The macOS App Sandbox is on in Release builds and off in Debug and Profile builds (so `flutter run` and the integration test read any folder). The app has `files.downloads.read-write` (the default output folder) and `files.user-selected.read-write` (a folder picked in the system panel or dropped on the window, to scan or to write to), and no network entitlement. The scanner inherits the app's sandbox, and with it the access to a dropped or picked folder. Signing and notarization are tracked in #28. `docs/desktop-macos-bundle.md` has the measurements.

### Folder, privacy and output (#64)

- The screen shows the offline statement first, then three parts: the folder (drop zone and picker button), what the report holds with a made-up path and a made-up 16-character identifier (`privacyExamplePath` and `privacyExampleHashed` in `scan_screen.dart`), and the output location. The start button and the scan status sit in a bar that is always in view.
- Drag and drop uses `desktop_drop`. `lib/scan/dropped_items.dart` decides what a drop means: exactly one folder selects it, anything else (a file, several items) is refused with a short message and the selection stays. One folder per scan.
- `lib/scan/preflight.dart` runs when the user presses start, before the scanner: the input exists, is a folder and can be listed; the output location is not the input or inside it (compared after resolving symbolic links, ignoring case on macOS and Windows); the output location can be created and written. Each problem names its recovery (another folder, or another output location) and the screen offers that action. Nothing is created inside the input.
- Where output goes: `codecensus` in the user's Downloads folder on macOS and in Documents on Windows (`defaultOutputRoot` in `lib/main.dart`), or the folder the user picks with 保存先を変更. macOS needs a visible folder because the sandboxed app's own Documents and temp folders sit hidden inside its container; the sandbox lists Downloads as a link into the container, which the app resolves so the screen shows `/Users/<name>/Downloads/codecensus`. An unsandboxed Debug run on macOS also writes there, and macOS may ask once for Downloads access. Each run gets a new folder there, `codecensus-<date>-<time>-<random>` (`lib/scan/run_folder.dart`). The name holds nothing of the input path. `createTemp` makes it atomically, so a folder is never reused or overwritten. The output location is held in memory only; the app restarts on the default (a folder picked in the sandbox is also only granted for the run, so persisting it would need a security-scoped bookmark, which is not worth a folder history).
- Clean-up policy: the app deletes only what it made and only when the run gave no result. A cancelled or failed run that left no report loses its folder; one that holds a report (the scanner finished before the cancel arrived) keeps it with `codecensus-incomplete.txt`. A finished run is the user's file: it stays in the output location until the user deletes it, and the screen says so. Nothing is ever put in the temp folder.
- No history: the app stores no recent folders and writes the selected path nowhere but the scanner's argument list (the report holds hashed identifiers). The integration test greps the app's support, cache and preferences locations for it. What the system folder dialog keeps differs by platform:
  - macOS, in the app's own preferences: when the panel closes, AppKit writes a bookmark of the picked folder under `NSOSPLastRootDirectory` (Debug: `~/Library/Preferences/jp.codecensus.codecensusDesktop.plist`, sandboxed Release: the same file inside the container). It survives a restart; decoded, it is the path the user picked. `macos/Runner/PanelState.swift` removes it (and the older `NSNavLast*` keys) after every panel (`forgettingPanel` in `lib/panel_state.dart`, through a method channel), at launch and at quit. `tool/test_panel_state.sh` runs that code on a seeded preferences domain and runs in the macOS CI job. The panel's other keys (window sizes) hold no path.
  - macOS, outside the app: a path typed into Go to Folder (Command+Shift+G) goes into `GoToField` and `GoToFieldHistory` of `com.apple.finder`, which the panel shows again in every app. That is Finder's own preferences, shared with all apps and written by the system, not by this app; the app does not edit another program's settings. The screen says so (`osMemoryMac`).
  - Windows, outside the app: the common file dialog keeps its last folder in the user's registry (documented as `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\ComDlg32`, `LastVisitedPidlMRU`, keyed by the executable name). `file_selector_windows` 0.9.3 passes only an initial directory and a button label to the dialog; it has no option to turn the memory off or to give the dialog its own state (`SetClientGuid`). The app cannot prevent it, and removing registry entries it did not write was judged worse than saying so: the screen says the dialog may keep the last folder (`osMemoryWindows`). Not observed on a Windows machine in this change.
- App name: the file names stay ASCII (`codecensus_desktop.app`, `codecensus_desktop.exe`, so the macOS bundle and Windows installer scripts and their tests keep working). The name people see is コードセンサス on the window title and macOS menus, and `Codecensus` in the Windows installer and Start menu.
