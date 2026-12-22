# Windows installer for the desktop app

The installer puts the codecensus desktop app and the matching `codecensus.exe` on a Windows PC. It needs no Flutter, Rust, Visual C++ redistributable or separate `codecensus` installation, and the app makes no network connection.

## Install

Run `codecensus-desktop-setup-<version>-x64.exe`. It installs for the current user under `%LOCALAPPDATA%\Programs\codecensus` and needs no administrator rights. The wizard is in Japanese on a Japanese Windows and in English otherwise.

For a managed rollout, run the installer silently. Add `/ALLUSERS` (and run it as administrator) for a machine-wide install under `Program Files`.

```powershell
.\codecensus-desktop-setup-0.2.0-x64.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR="C:\Tools\codecensus"
```

Uninstall from Settings, Apps, or run `unins000.exe /VERYSILENT` from the install folder.

## Verify the download

Each installer ships with a `.sha256` file in `sha256sum` format, like the CLI archives. Compare it with the file you downloaded.

```powershell
(Get-FileHash .\codecensus-desktop-setup-0.2.0-x64.exe -Algorithm SHA256).Hash.ToLower()
Get-Content .\codecensus-desktop-setup-0.2.0-x64.exe.sha256
```

## Signing status

The installer, the app (`codecensus_desktop.exe`) and the scanner (`codecensus.exe`) are signed by SignPath Foundation when the release workflow is configured for it. The [code signing policy](code-signing-policy.md) says how, and which settings turn it on. Signing identities are tracked in [#28](https://github.com/cis-gk-dev/codecensus/issues/28), and the free SignPath Foundation route in [#94](https://github.com/cis-gk-dev/codecensus/issues/94). A release made without those settings is **unsigned**. Check which one you have:

```powershell
Get-AuthenticodeSignature .\codecensus-desktop-setup-0.2.0-x64.exe | Format-List Status,SignerCertificate
```

`Valid` with a signer certificate that names SignPath Foundation is signed. `NotSigned` is unsigned. On Windows 11 Pro 26H2 (Japanese, build 26300), the unsigned release installer with a Mark-of-the-Web showed a dialog. Its title was 「開いているファイル - セキュリティの警告」. It asked 「発行元を確認できませんでした。このソフトウェアを実行しますか?」, showed 発行元 「不明な発行元」, and had buttons 「実行(R)」 and 「キャンセル」. After checking the SHA-256 above, choose 実行(R). Other Windows versions can show SmartScreen "Windows protected your PC". A newly signed download can also show it until the file has a reputation. Choose "More info", then "Run anyway".

The uninstaller, the Flutter engine DLLs and the Visual C++ runtime DLLs are not signed by this project.

## What it bundles and how versions are kept in step

The release workflow (`.github/workflows/release.yml`, job `installer`) builds the installer after the CLI archives. It takes `codecensus.exe` out of the `x86_64-pc-windows-msvc` archive built in the same run, so the scanner in the installer is byte for byte the scanner in the CLI release. The app is built with `--dart-define=CODECENSUS_VERSION=<Cargo.toml version>`. The same version goes into the Windows version resource of the three Windows files (`flutter build windows --build-name`, `build-installer.ps1 -Version`, and `build.rs` for the scanner), because SignPath Foundation requires the product name and product version in every signed file. The release workflow reads them back with `scripts/assert-windows-version.ps1`. At startup the app runs `codecensus.exe version` and compares the first line with that version. A missing, crashing, hanging or different scanner shows the missing-scanner screen instead of the scan screen.

The installer also carries `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll` beside the app, so a PC without the Visual C++ redistributable still starts it.

Installer technology: [Inno Setup](https://jrsoftware.org/isinfo.php). It is free, a single script builds it (`desktop/windows/installer/codecensus.iss`), it installs per user without administrator rights, it supports `/VERYSILENT` for IT, and it ships a Japanese wizard. MSIX needs a trusted signature to install at all, so it cannot ship unsigned. WiX produces an MSI, which can be added later if IT asks for Group Policy deployment.

## The offline test in CI

`desktop/windows/installer/test-installed.ps1` runs on `windows-latest` after the installer is built. It approximates the clean-machine test with networking off:

0. Checks the installer, the installed app and the installed scanner. With signing on, each must be `Valid` and signed by SignPath Foundation. With signing off, each must be `NotSigned`, so a build meant to be signed cannot pass as unsigned.
1. Installs silently into a folder that does not exist yet and checks the app, scanner, runtime DLLs and Flutter data are there. The installed scanner must hash the same as the CLI release's `codecensus.exe`.
2. Adds Windows Firewall rules that block all outbound traffic for the installed app and scanner, and turns on auditing of blocked connections (Security event 5157, which names the program).
3. Runs a control first: a copy of `curl.exe` under a blocked path must fail and produce a 5157 event. This shows the audit can see an attempt.
4. Scans `fixtures/mixed-small` with the installed scanner and compares the report with a scan by the release binary.
5. Starts the installed app for 10 seconds and checks it has no non-loopback TCP connection. Starts the app with the scanner deleted, and with a program that is not codecensus in its place, and checks it keeps running.
6. Asserts no 5157 event exists for any other program after the control, then uninstalls and checks the folder is gone.

The Dart integration test (`desktop/integration_test/scan_test.dart`) also runs on Windows in `desktop.yml`: the app scans a fixture through its bundled scanner and the totals on screen match the CLI's report.

## What a human still checks on a real clean machine

CI runs on a runner that has Visual Studio, Flutter and a network, so it cannot prove a clean PC. Before the first client release, on a Windows 10 or 11 PC or VM with no developer tools and its network adapter disabled:

- [ ] Install, start the app from the Start menu, choose a folder, press 分析を開始 and read the result.
- [ ] Capture outbound connection attempts during the run (for example Windows Firewall auditing with a default outbound block, Sysmon event 3, or Wireshark on a host-only adapter) and record the method and result on #72.
- [ ] Note the SmartScreen prompt wording the client staff will see.
- [ ] Remove or replace `codecensus.exe` in the install folder and check the missing-scanner screen appears (CI checks only that the app keeps running, because it cannot read the screen).
