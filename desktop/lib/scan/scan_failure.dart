/// Why a scan produced no result. Each kind has one row in
/// `lib/ui/failure_responses.dart`, which holds its Japanese text and next
/// action.
///
/// Exit codes are the CLI's (`after_help` in `src/main.rs`): 1 is a failure
/// with no report, 2 is a clap usage error, and 0 and 3 write a report. User
/// cancellation is not a failure and has its own state.
enum ScanFailureKind {
  /// The scanner could not be started: missing, not executable, or removed
  /// after the startup check.
  scannerMissing,

  /// Exit 1: the scan or its output failed and no report was written. Covers
  /// everything the CLI finds after parsing its arguments, such as a missing
  /// folder, an unwritable output folder or `--privacy plain` without
  /// `--confirm-plain`.
  scanFailed,

  /// Exit 2: clap rejected the arguments.
  usageRejected,

  /// Any other exit: killed by a signal (a negative code on POSIX), a crash,
  /// or a code the CLI does not define.
  unexpectedExit,

  /// The scanner exited 0 or 3, but the JSON or HTML report is not there.
  reportMissing,

  /// The report file is not valid JSON, or lacks a field the app reads.
  reportUnreadable,

  /// The report's `meta.schema_version` has a major version the app does not
  /// support.
  reportIncompatible,

  /// The report's `meta.privacy` differs from the level the app requested.
  privacyMismatch,
}

/// The newest [bufferedLines] lines the scanner wrote to stderr, each cut to
/// [maxLineLength] characters. Kept in memory for the collapsed details view
/// only: never logged, never written to a file.
class StderrTail {
  StderrTail({this.bufferedLines = 40, this.maxLineLength = 500});

  final int bufferedLines;
  final int maxLineLength;
  final List<String> _lines = [];

  /// Appends one line, dropping the oldest when the buffer is full. Blank
  /// lines are dropped.
  void add(String line) {
    final trimmed = line.trimRight();
    if (trimmed.isEmpty) return;
    if (_lines.length == bufferedLines) _lines.removeAt(0);
    _lines.add(
      trimmed.length > maxLineLength
          ? '${trimmed.substring(0, maxLineLength)}…'
          : trimmed,
    );
  }

  List<String> get lines => List.unmodifiable(_lines);
}

/// A scan that ended without a result: its kind, the scanner's exit code
/// when it had one, and the stderr tail for the details view.
class ScanFailure {
  const ScanFailure(this.kind, {this.exitCode, this.stderrTail = const []});

  /// The failure for a scanner that exited with [exitCode] and wrote no
  /// usable report, or never started when it is null.
  factory ScanFailure.fromExit(int? exitCode, List<String> stderrTail) =>
      ScanFailure(
        switch (exitCode) {
          null => ScanFailureKind.scannerMissing,
          1 => ScanFailureKind.scanFailed,
          2 => ScanFailureKind.usageRejected,
          _ => ScanFailureKind.unexpectedExit,
        },
        exitCode: exitCode,
        stderrTail: stderrTail,
      );

  final ScanFailureKind kind;
  final int? exitCode;
  final List<String> stderrTail;
}
