import 'dart:async';
import 'dart:convert';
import 'dart:io';

/// The scanner version this app was built with, passed as
/// `--dart-define=CODECENSUS_VERSION=<Cargo.toml version>`. Release builds
/// always set it. When it is empty (local and test builds) the check only
/// requires a working `codecensus` scanner.
const builtScannerVersion = String.fromEnvironment('CODECENSUS_VERSION');

/// Runs `<scanner> version` and returns its exit code and stdout, or null when
/// it does not finish in time.
typedef VersionRunner = Future<(int, String)?> Function(String scannerPath);

/// True when the scanner at [scannerPath] runs and reports the version this
/// app was built with. A missing file, a crash, a hang or any other output is
/// false. `codecensus version` prints `codecensus <version>` on its first line.
Future<bool> bundledScannerMatches(
  String scannerPath, {
  String expectedVersion = builtScannerVersion,
  VersionRunner runVersion = _runVersion,
}) async {
  try {
    final result = await runVersion(scannerPath);
    if (result == null || result.$1 != 0) return false;
    final firstLine = LineSplitter.split(result.$2).firstOrNull ?? '';
    const prefix = 'codecensus ';
    if (!firstLine.startsWith(prefix)) return false;
    final reported = firstLine.substring(prefix.length).trim();
    return reported.isNotEmpty &&
        (expectedVersion.isEmpty || reported == expectedVersion);
  } on Object {
    return false;
  }
}

Future<(int, String)?> _runVersion(String scannerPath) async {
  final process = await Process.start(scannerPath, [
    'version',
  ], runInShell: false);
  final stdout = utf8.decodeStream(process.stdout);
  process.stderr.drain<void>();
  try {
    final code = await process.exitCode.timeout(const Duration(seconds: 10));
    return (code, await stdout);
  } on TimeoutException {
    process.kill();
    return null;
  }
}
