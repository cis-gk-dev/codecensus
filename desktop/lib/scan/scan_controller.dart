import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';

import 'report_summary.dart';
import 'scan_failure.dart';
import 'scan_progress.dart';
import 'scan_request.dart';
import 'scanner_process.dart';

/// What the scan screen shows: idle, folderChosen, scanning, then succeeded,
/// failed or cancelled. Cancelling is the wait for the scanner to exit.
sealed class ScanState {
  const ScanState();
}

class Idle extends ScanState {
  const Idle();
}

class FolderChosen extends ScanState {
  const FolderChosen(this.folder);

  final Directory folder;
}

class Scanning extends ScanState {
  const Scanning(this.folder, [this.progress = const ProgressUnknown()]);

  final Directory folder;
  final ScanProgress progress;
}

class Cancelling extends ScanState {
  const Cancelling(this.folder);

  final Directory folder;
}

/// The scanner was stopped. There is no result to show.
class Cancelled extends ScanState {
  const Cancelled(this.folder);

  final Directory folder;
}

/// A scan with a usable report. [partial] is the scanner's exit 3: some
/// first-party files were not analyzed, and the summary says which and why.
class Succeeded extends ScanState {
  const Succeeded(
    this.folder,
    this.outDir,
    this.summary, {
    this.partial = false,
    this.stderrTail = const [],
  });

  final Directory folder;

  /// The folder holding the report files.
  final Directory outDir;
  final ReportSummary summary;
  final bool partial;
  final List<String> stderrTail;
}

/// A scan with no usable result. Holds nothing from an earlier scan.
class Failed extends ScanState {
  const Failed(this.folder, this.failure);

  final Directory folder;
  final ScanFailure failure;
}

typedef ScanRunner = Future<ScanOutcome> Function(
  ScanRequest request,
  ScanControl control,
);
typedef OutDirFactory = Future<Directory> Function();
typedef ReportReader = Future<ReportSummary> Function(String reportJsonPath);

/// Moves the screen through [ScanState]. Each scan gets its own new output
/// folder, so an earlier report is never overwritten.
class ScanController extends ChangeNotifier {
  ScanController({
    required this.runScan,
    required this.newOutDir,
    this.readReport = readReportSummary,
  });

  final ScanRunner runScan;
  final OutDirFactory newOutDir;
  final ReportReader readReport;

  ScanState _state = const Idle();
  ScanState get state => _state;

  Future<void>? _running;
  Completer<void>? _cancel;

  void chooseFolder(Directory folder) {
    if (_state is Scanning || _state is Cancelling) return;
    _set(FolderChosen(folder));
  }

  Future<void> start() {
    final folder = switch (_state) {
      FolderChosen(:final folder) ||
      Succeeded(:final folder) ||
      Failed(:final folder) ||
      Cancelled(:final folder) => folder,
      Idle() || Scanning() || Cancelling() => null,
    };
    if (folder == null) return Future.value();
    return _running = _scan(folder);
  }

  /// Back to a chosen folder with the scan's default settings, so a scan the
  /// scanner rejected can start again. The folder is the only setting the app
  /// keeps today; settings added later reset here.
  void resetToDefaults() {
    final folder = switch (_state) {
      Failed(:final folder) => folder,
      _ => null,
    };
    if (folder != null) _set(FolderChosen(folder));
  }

  /// Stops the running scan and completes once the scanner has exited. Does
  /// nothing when no scan is running.
  Future<void> cancel() async {
    final cancel = _cancel;
    final current = _state;
    if (cancel != null && current is Scanning) {
      _set(Cancelling(current.folder));
      cancel.complete();
    }
    await _running;
  }

  Future<void> _scan(Directory folder) async {
    final cancel = _cancel = Completer<void>();
    _set(Scanning(folder));
    try {
      final outDir = await newOutDir();
      final request = ScanRequest(input: folder, outDir: outDir);
      final outcome = await runScan(
        request,
        ScanControl(
          reportProgress: (progress) {
            if (_state is Scanning) _set(Scanning(folder, progress));
          },
          cancelled: cancel.future,
        ),
      );
      // A cancelled run is never a result, whatever the scanner finished.
      if (cancel.isCompleted) return _set(Cancelled(folder));
      final result = await _resultOf(folder, outDir, request, outcome);
      _set(cancel.isCompleted ? Cancelled(folder) : result);
    } on Object {
      // The scan could not even be set up (no output folder). Raw errors can
      // quote local paths, so the UI shows only the failure kind.
      _set(
        cancel.isCompleted
            ? Cancelled(folder)
            : Failed(folder, const ScanFailure(ScanFailureKind.scanFailed)),
      );
    } finally {
      _cancel = null;
    }
  }

  /// The end state for [outcome]. A report is read and checked here; any
  /// problem with it is a [Failed], never a half-shown result.
  Future<ScanState> _resultOf(
    Directory folder,
    Directory outDir,
    ScanRequest request,
    ScanOutcome outcome,
  ) async {
    switch (outcome) {
      case ScanSucceeded(
        :final reportJsonPath,
        :final partial,
        :final stderrTail,
      ):
        ScanFailure failure(ScanFailureKind kind) =>
            ScanFailure(kind, stderrTail: stderrTail);
        try {
          final summary = await readReport(reportJsonPath);
          verifyPrivacy(summary, request.privacy);
          return Succeeded(
            folder,
            outDir,
            summary,
            partial: partial,
            stderrTail: stderrTail,
          );
        } on ReportProblem catch (problem) {
          return Failed(folder, failure(problem.kind));
        } on Object {
          // Parse errors can quote report content, so none of it is kept.
          return Failed(folder, failure(ScanFailureKind.reportUnreadable));
        }
      case ScanFailed(:final exitCode, :final stderrTail):
        return Failed(folder, ScanFailure.fromExit(exitCode, stderrTail));
      case ScanCancelled():
        return Cancelled(folder);
    }
  }

  void _set(ScanState next) {
    _state = next;
    notifyListeners();
  }
}
