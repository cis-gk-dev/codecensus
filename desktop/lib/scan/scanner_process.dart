import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:path/path.dart' as p;

import 'unfinished_run.dart';
import 'scan_progress.dart';
import 'scan_request.dart';

export 'unfinished_run.dart' show reportJsonFileName;

const reportHtmlFileName = 'codecensus-report.html';

/// The scanner wrote a report but coverage is partial (a first-party file
/// failed or was over the size cap). The summary shows why, so it is not a
/// failed scan. Exit 1 means no report was written.
const partialCoverageExitCode = 3;

sealed class ScanOutcome {
  const ScanOutcome();
}

/// The scanner wrote a report: it exited 0, or with partial coverage. The
/// report file is not read here.
class ScanSucceeded extends ScanOutcome {
  const ScanSucceeded(this.reportJsonPath);

  final String reportJsonPath;
}

/// Any other end. [exitCode] is null when the scanner never started.
class ScanFailed extends ScanOutcome {
  const ScanFailed(this.exitCode);

  final int? exitCode;
}

/// The user stopped the scan and the scanner has exited. Whatever the
/// scanner wrote is not a result.
class ScanCancelled extends ScanOutcome {
  const ScanCancelled();
}

/// What a running scan reports to its owner and listens for.
class ScanControl {
  const ScanControl({required this.reportProgress, required this.cancelled});

  /// Called for each progress line that could be read.
  final void Function(ScanProgress progress) reportProgress;

  /// Completes when the user asks to stop.
  final Future<void> cancelled;
}

/// The only place that starts the scanner. Runs the executable at
/// [scannerPath] with an argument list and no shell, and looks nothing up on
/// PATH.
class ScannerProcess {
  ScannerProcess(
    this.scannerPath, {
    this.killGrace = const Duration(seconds: 5),
  }) : assert(p.isAbsolute(scannerPath), 'scanner path must be absolute');

  final String scannerPath;

  /// How long a stopped scanner gets to exit before it is killed outright.
  final Duration killGrace;

  /// `scan <folder> --out <dir> --privacy <level>`.
  static List<String> arguments(ScanRequest request) => [
    'scan',
    request.input.path,
    '--out',
    request.outDir.path,
    '--privacy',
    request.privacy.cliValue,
  ];

  /// Progress is read from stderr and never decides the outcome: only the
  /// exit does. When [ScanControl.cancelled] completes the scanner is killed,
  /// awaited, and the outcome is [ScanCancelled] whatever its exit code.
  Future<ScanOutcome> run(ScanRequest request, ScanControl control) async {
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
    var exited = false;
    var cancelRequested = false;
    Timer? killTimer;
    unawaited(
      control.cancelled.then((_) {
        if (exited) return; // the pid may be reused by now
        cancelRequested = true;
        process.kill();
        killTimer = Timer(killGrace, () => process.kill(ProcessSignal.sigkill));
      }),
    );
    // A pipe nobody reads fills up and stalls the scanner, so both streams
    // are drained until it exits.
    final results = await Future.wait([
      process.stdout.drain<void>(),
      _readProgress(process.stderr, control.reportProgress),
      process.exitCode,
    ]);
    exited = true;
    killTimer?.cancel();
    if (cancelRequested) {
      await discardUnfinishedRun(request.outDir);
      return const ScanCancelled();
    }
    final exitCode = results[2] as int;
    if (exitCode != 0 && exitCode != partialCoverageExitCode) {
      return ScanFailed(exitCode);
    }
    return ScanSucceeded(p.join(request.outDir.path, reportJsonFileName));
  }

  static Future<void> _readProgress(
    Stream<List<int>> stderr,
    void Function(ScanProgress) report,
  ) => stderr
      .transform(const Utf8Decoder(allowMalformed: true))
      .transform(const LineSplitter())
      .forEach((line) {
        final progress = parseProgressLine(line);
        if (progress != null) report(progress);
      });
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
