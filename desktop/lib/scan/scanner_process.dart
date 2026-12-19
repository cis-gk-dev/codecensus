import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:path/path.dart' as p;

import 'scan_failure.dart';
import 'scan_progress.dart';
import 'scan_request.dart';
import 'unfinished_run.dart';

export 'unfinished_run.dart' show reportJsonFileName;

const reportHtmlFileName = 'codecensus-report.html';

/// The scanner wrote a report but coverage is partial (a first-party file
/// failed or was over the size cap, or a directory was unreadable). The
/// summary shows why, so it is not a failed scan. Exit 1 means no report was
/// written; exit 2 is left to clap's usage errors (`Outcome` in `src/scan.rs`).
const partialCoverageExitCode = 3;

sealed class ScanOutcome {
  const ScanOutcome();
}

/// The scanner exited 0, or 3 for partial coverage ([partial]). The report
/// file is not read here, and may turn out to be missing or unusable.
class ScanSucceeded extends ScanOutcome {
  const ScanSucceeded(
    this.reportJsonPath, {
    this.partial = false,
    this.stderrTail = const [],
  });

  final String reportJsonPath;
  final bool partial;

  /// The end of the scanner's stderr, for the details view only.
  final List<String> stderrTail;
}

/// Any other end. [exitCode] is null when the scanner never started.
/// [stderrTail] is for the details view only.
class ScanFailed extends ScanOutcome {
  const ScanFailed(this.exitCode, [this.stderrTail = const []]);

  final int? exitCode;
  final List<String> stderrTail;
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

  /// `scan <folder> --out <dir> --privacy <level>`, plus `--confirm-plain`
  /// only for a plain scan the user confirmed.
  static List<String> arguments(ScanRequest request) => [
    'scan',
    request.input.path,
    '--out',
    request.outDir.path,
    '--privacy',
    request.privacy.cliValue,
    if (request.confirmPlain) '--confirm-plain',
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
    final tail = StderrTail();
    final results = await Future.wait([
      process.stdout.drain<void>(),
      _readStderr(process.stderr, control.reportProgress, tail),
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
      return ScanFailed(exitCode, tail.lines);
    }
    return ScanSucceeded(
      p.join(request.outDir.path, reportJsonFileName),
      partial: exitCode == partialCoverageExitCode,
      stderrTail: tail.lines,
    );
  }

  /// Progress lines go to [report]; every other line goes to [tail].
  static Future<void> _readStderr(
    Stream<List<int>> stderr,
    void Function(ScanProgress) report,
    StderrTail tail,
  ) => stderr
      .transform(const Utf8Decoder(allowMalformed: true))
      .transform(const LineSplitter())
      .forEach((line) {
        final progress = parseProgressLine(line);
        if (progress != null) {
          report(progress);
        } else {
          tail.add(line);
        }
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
