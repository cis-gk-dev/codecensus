import 'dart:io';

import 'package:path/path.dart' as p;

import 'scan_request.dart';

/// File name the scanner writes into `--out` (see `REPORT_FILE_NAME` in the
/// Rust crate).
const reportJsonFileName = 'codecensus-report.json';

sealed class ScanOutcome {
  const ScanOutcome();
}

/// The scanner exited 0. The report file is not read here.
class ScanSucceeded extends ScanOutcome {
  const ScanSucceeded(this.reportJsonPath);

  final String reportJsonPath;
}

/// Any other end. [exitCode] is null when the scanner never started.
class ScanFailed extends ScanOutcome {
  const ScanFailed(this.exitCode);

  final int? exitCode;
}

/// The only place that starts the scanner. Runs the executable at
/// [scannerPath] with an argument list and no shell, and looks nothing up on
/// PATH.
class ScannerProcess {
  ScannerProcess(this.scannerPath)
    : assert(p.isAbsolute(scannerPath), 'scanner path must be absolute');

  final String scannerPath;

  /// `scan <folder> --out <dir> --privacy <level>`.
  static List<String> arguments(ScanRequest request) => [
    'scan',
    request.input.path,
    '--out',
    request.outDir.path,
    '--privacy',
    request.privacy.cliValue,
  ];

  Future<ScanOutcome> run(ScanRequest request) async {
    final Process process;
    try {
      process = await Process.start(
        scannerPath,
        arguments(request),
        runInShell: false,
      );
    } on ProcessException {
      return const ScanFailed(null);
    }
    // A pipe nobody reads fills up and stalls the scanner, so both streams
    // are drained until it exits. Their content is not used.
    final results = await Future.wait([
      process.stdout.drain<void>(),
      process.stderr.drain<void>(),
      process.exitCode,
    ]);
    final exitCode = results[2] as int;
    if (exitCode != 0) return ScanFailed(exitCode);
    return ScanSucceeded(p.join(request.outDir.path, reportJsonFileName));
  }
}

/// Where the bundled scanner sits relative to the running app executable.
///
/// macOS: `<App>.app/Contents/MacOS/<app>` and `<App>.app/Contents/Helpers/codecensus`.
/// Windows: next to the app executable.
String bundledScannerPath(String resolvedExecutable, {bool? windows}) {
  final isWindows = windows ?? Platform.isWindows;
  final context = isWindows ? p.windows : p.posix;
  final dir = context.dirname(resolvedExecutable);
  return isWindows
      ? context.join(dir, 'codecensus.exe')
      : context.normalize(context.join(dir, '..', 'Helpers', 'codecensus'));
}
