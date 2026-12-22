# macOS app for the desktop app

`codecensus-desktop-<version>-macos-universal.dmg` holds the codecensus desktop app with the matching scanner inside it. It runs on Apple silicon and Intel Macs (macOS 12 or later), needs no Flutter, Rust or separate `codecensus` installation, and the app has no network entitlement.

## Install

Open the `.dmg`, drag `codecensus_desktop` onto the Applications shortcut, eject the image and start the app. The app is not signed yet, so macOS blocks the first start; see below.

## Verify the download

Each `.dmg` ships with a `.sha256` file in `shasum` format, like the CLI archives.

```sh
shasum -a 256 codecensus-desktop-0.2.0-macos-universal.dmg
cat codecensus-desktop-0.2.0-macos-universal.dmg.sha256
```

## Signing and notarization status

Nothing is signed with a company identity yet, and nothing is notarized. Signing waits for the Apple Developer ID in [#28](https://github.com/cis-gk-dev/codecensus/issues/28); the owner deferred Apple signing and notarization until budget is available.

| Part | State |
| --- | --- |
| App, `Contents/Helpers/codecensus` | Ad-hoc signed by the build (needed to run on Apple silicon and to carry the sandbox entitlements). No Developer ID. |
| `.dmg` | Unsigned, not notarized, not stapled. |

`release.yml` (job `macos-app`) has the Developer ID, notarization and stapling steps already, switched off with `if: ${{ false && ... }}`. #28 must provide a Developer ID Application certificate, a notarytool credential and a keychain on the runner. Then enable the steps and set `EXPECTED_SIGNATURE=developer-id` on the test step, which until then asserts the ad-hoc state.

### Opening an unsigned app

A downloaded app carries a quarantine mark, and Gatekeeper rejects an app without a Developer ID (`spctl --assess` rejects a quarantined copy of the build). After checking the SHA-256 above:

- macOS 15 and later: open the app once, close the warning, then open System Settings, Privacy & Security, scroll to Security, and choose "Open Anyway" for codecensus_desktop.
- macOS 14 and earlier: Control-click the app, choose Open, then Open again.
- Either version, in Terminal: `xattr -dr com.apple.quarantine /Applications/codecensus_desktop.app`.

These steps come from Apple's documented Gatekeeper behavior and are not yet confirmed on a real download (see the human checklist).

## What it bundles and how versions are kept in step

The `macos-app` job runs after the CLI archives. It takes `codecensus` out of the `aarch64-apple-darwin` and `x86_64-apple-darwin` archives built in the same run and joins them with `lipo` into one universal scanner, so the app carries the CLI release's machine code for both architectures. The app is built with `--dart-define=CODECENSUS_VERSION=<Cargo.toml version>`. At startup it runs `Contents/Helpers/codecensus version` and compares the first line, as on Windows. A missing, crashing or different scanner shows the missing-scanner screen.

One universal image was chosen over one image per architecture so staff on mixed fleets get one file. It costs a larger download (about 33 MB).

Disk image, not zip: the image gives the familiar drag-to-Applications install, keeps the signature and attributes intact, and can be signed, notarized and stapled as a whole later. A zip would be smaller but leaves the app in the Downloads folder.

The bundled scanner is re-signed ad hoc, so its bytes differ from the archive's. The test therefore compares the machine code and data sections (`otool -t`, `otool -d`) of each slice with the archive binary.

## The App Sandbox

Release builds run in the App Sandbox with three entitlements (`desktop/macos/Runner/Release.entitlements`) and no network entitlement:

- `com.apple.security.files.downloads.read-write`: the default output folder is `~/Downloads/codecensus`.
- `com.apple.security.files.user-selected.read-write`: a folder the user picks with the system panel (to scan, or as another output folder), or drops on the window, can be read and written.
- `com.apple.security.app-sandbox`.

The scanner is signed with `com.apple.security.app-sandbox` and `com.apple.security.inherit` (`desktop/macos/Runner/Scanner.entitlements`), so it runs inside the app's sandbox and has the same file access. Debug and Profile builds keep the sandbox off.

Why Downloads. A sandboxed app's `Documents` is a hidden folder inside its container (`~/Library/Containers/jp.codecensus.codecensusDesktop/Data/Documents`), and so is its temp folder, so a report written there is hard for staff to find and hand over. Downloads is a real, visible folder that the downloads entitlement opens without a panel. The container's `Downloads` entry is a symbolic link to `~/Downloads`; the app resolves it, so the screen shows `/Users/<name>/Downloads/codecensus`. The Debug build (no sandbox) uses the same folder, so what developers see is what staff see. Windows keeps `Documents\codecensus`: there is no sandbox to work around, and Documents is where the Windows user already looks.

Measured on macOS 27.2.1, Apple silicon, ad-hoc signed Release build built as `release.yml` builds it, driven through the accessibility tree and real mouse events, with a screenshot of the window per step:

- Default root: the screen shows `/Users/<name>/Downloads/codecensus`. A scan writes `codecensus-<time>-<random>/` there, with both report files. 出力フォルダーを開く and HTMLレポートを開く open that real path (Chrome showed `/Users/<name>/Downloads/codecensus/codecensus-.../codecensus-report.html`).
- Chosen root: 保存先を変更 opens the system panel, and a folder picked there (`~/cc-test-out-chosen`, outside the container) receives the run folder from the scanner child.
- Folder picked in the panel: scans, totals as the CLI's.
- Dropped folder: a folder dragged from a Finder window onto the app window (`~/cc-test-input`, outside the container) is selected, and the scanner reads it (3 files). A drop gives the app access to the dropped item, and the scanner inherits it, so no panel is needed. Control: a sandboxed process with the same entitlements but no panel or drop cannot list that folder ("you don't have permission").
- No macOS prompt appeared for Downloads on this Mac. Another app's pending Automation prompt was on screen the whole time and was not touched.

Consequences:

- The signed scanner starts only as a child of the sandboxed app. Run on its own it is killed at once. The CLI archives are unaffected; only the copy inside the app is signed this way.
- The chosen output folder lives in memory only. The grant for a picked folder lasts for the run of the app, so the app starts on the default again. A security-scoped bookmark would be needed to keep it across launches, and the app keeps no folder history (#64), so none is used.
- A dropped folder that the user may not read (for example another user's) is refused by the check before the scan, as without the sandbox.

## The offline test in CI

`desktop/tool/test_macos_bundle.sh` runs on `macos-latest` after the image is built. It approximates the clean-machine test with networking off:

1. Opens the image, checks the Applications shortcut and copies the app to a fresh folder.
2. Checks the architectures, the signature state, and the entitlements of the app (exactly sandbox, downloads read-write and user-selected read-write, so no `network.*` key) and of the scanner (sandbox, inherit). Checks the scanner's machine code equals the release archive's for each architecture.
3. Scans `fixtures/mixed-small` with a copy of the bundled scanner's slice signed without the sandbox entitlements (the real one cannot run outside the app), and compares the report with a scan by the release binary.
4. Creates a group, loads a `pf` rule that blocks outbound TCP and UDP for it (loopback stays open), and runs processes in that group (root drops to the runner's user and that group).
5. Positive control: `curl https://github.com/` succeeds outside the group and fails inside it, and the block rule counts packets for it.
6. Scans the fixture in the group, starts the packaged app in the group for 10 seconds, and checks it stays running, holds no non-loopback socket, and that the block rule's packet count did not rise after the control.

The Dart integration test (`desktop/integration_test/scan_test.dart`) runs on macOS in `desktop.yml`: the debug app, with the sandbox off, scans a fixture through its bundled scanner and the totals on screen match the CLI's report.

What CI cannot show: the sandboxed release app picking a folder and scanning it. The runner cannot drive the open panel, and the test process cannot run the entitled scanner on its own. The scan is checked on a copy without the entitlements; the sandbox result above comes from a manual run.

## What a human still checks on a real clean machine

Before the first client release, on a Mac or VM with no developer tools, with Wi-Fi and Ethernet off:

- [ ] Copy the `.dmg` over (AirDrop or a USB stick, so it carries a quarantine mark if it came from a browser), open the app through the Gatekeeper steps above, choose a folder, press 分析を開始 and read the result.
- [ ] Capture outbound connection attempts during the run and record the method and result on #73. For example `sudo nettop -p <pid> -L 0` or Little Snitch in alert mode, or Wireshark on the interface with the cable back in a host-only network.
- [ ] Note the Gatekeeper wording and steps your macOS version shows, and fix this page if it differs.
- [ ] On an Intel Mac, repeat the scan. CI proves only that the x86_64 slice exists and matches the release archive; it cannot run it on an arm64 runner.
- [ ] Scan a folder, then press both open buttons and look for the report in `~/Downloads/codecensus`. Confirm no macOS prompt about Downloads or other apps' data appears, and that dropping a folder from Finder works.
- [ ] Delete or replace `Contents/Helpers/codecensus` and check the missing-scanner screen appears (CI cannot read the screen).
- [ ] After #28: confirm the signed image opens with no warning and `spctl --assess` accepts it after notarization.
