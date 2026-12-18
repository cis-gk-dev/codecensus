import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';

import 'report_summary.dart';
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

class Succeeded extends ScanState {
  const Succeeded(this.folder, this.outDir, this.summary);

  final Directory folder;

  /// The folder holding the report files.
  final Directory outDir;
  final ReportSummary summary;
}

class Failed extends ScanState {
  const Failed(this.folder);

  final Directory folder;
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
      final outcome = await runScan(
        ScanRequest(input: folder, outDir: outDir),
        ScanControl(
          reportProgress: (progress) {
            if (_state is Scanning) _set(Scanning(folder, progress));
          },
          cancelled: cancel.future,
        ),
      );
      // A cancelled run is never a result, whatever the scanner finished.
      if (cancel.isCompleted) return _set(Cancelled(folder));
      switch (outcome) {
        case ScanSucceeded(:final reportJsonPath):
          final summary = await readReport(reportJsonPath);
          _set(
            cancel.isCompleted
                ? Cancelled(folder)
                : Succeeded(folder, outDir, summary),
          );
        case ScanFailed():
          _set(Failed(folder));
        case ScanCancelled():
          _set(Cancelled(folder));
      }
    } on Object {
      // The UI shows one generic message; raw errors can quote local paths.
      _set(cancel.isCompleted ? Cancelled(folder) : Failed(folder));
    } finally {
      _cancel = null;
    }
  }

  void _set(ScanState next) {
    _state = next;
    notifyListeners();
  }
}
