# macOS app for the desktop app

`codecensus-desktop-<version>-macos-universal.dmg` holds the codecensus desktop app with the matching scanner inside it. It runs on Apple silicon and Intel Macs (macOS 12 or later), needs no Flutter, Rust or separate `codecensus` installation, and the app has no network entitlement.

## Install

Open the `.dmg`, drag `codecensus_desktop` onto the Applications shortcut, eject the image and start the app. The app is not signed yet, so macOS blocks the first start; see below.

## Verify the download

Each `.dmg` ships with a `.sha256` file in `shasum` format, like the CLI archives.

```sh
shasum -a 256 codecensus-desktop-0.1.0-macos-universal.dmg
cat codecensus-desktop-0.1.0-macos-universal.dmg.sha256
```

## Signing and notarization status

Nothing is signed with a company identity yet, and nothing is notarized. Signing waits for the Apple Developer ID in [#28](https://github.com/rafazafar/codecensus/issues/28).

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

Release builds run in the App Sandbox. The app has `com.apple.security.files.user-selected.read-only` and no network entitlement. The scanner is signed with `com.apple.security.app-sandbox` and `com.apple.security.inherit` (`desktop/macos/Runner/Scanner.entitlements`), so it runs inside the app's sandbox and can read the folder the user picked. Debug and Profile builds keep the sandbox off.

Measured on macOS 27.2.1, Apple silicon, ad-hoc signed Release build, driving the real folder picker by its accessibility tree:

- Pick a folder in the system open panel, press 分析を開始: the scan succeeds and the totals appear (3 files, 15 lines of code for `fixtures/mixed-small`). The picked folder was outside the app's container.
- The report is written under `~/Library/Containers/jp.codecensus.codecensusDesktop/Data/tmp/codecensus-*`, because `Directory.systemTemp` is the container's temporary folder in a sandbox.
- Control: with the sandbox on but without `files.user-selected.read-only`, the open panel does not appear, so the entitlement is what grants the folder.

Consequences:

- The signed scanner starts only as a child of the sandboxed app. Run on its own it is killed at once. The CLI archives are unaffected; only the copy inside the app is signed this way.
- Report location is the container's temp folder. #83's "open report" and "open folder" buttons (`url_launcher` with a `file:` URI) were not tried under the sandbox. Another app opening a file in this container may show a macOS "access data from other apps" prompt. Check that before the feature ships, or write reports somewhere the user chooses with a read-write entitlement.

## The offline test in CI

`desktop/tool/test_macos_bundle.sh` runs on `macos-latest` after the image is built. It approximates the clean-machine test with networking off:

1. Opens the image, checks the Applications shortcut and copies the app to a fresh folder.
2. Checks the architectures, the signature state, and the entitlements of the app (sandbox, user-selected read-only, no `network.*` key) and of the scanner (sandbox, inherit). Checks the scanner's machine code equals the release archive's for each architecture.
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
- [ ] Delete or replace `Contents/Helpers/codecensus` and check the missing-scanner screen appears (CI cannot read the screen).
- [ ] After #28: confirm the signed image opens with no warning and `spctl --assess` accepts it after notarization.
