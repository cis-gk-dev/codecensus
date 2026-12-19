import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';

import 'dropped_items.dart';
import 'preflight.dart';
import 'report_summary.dart';
import 'run_folder.dart';
import 'scan_failure.dart';
import 'scan_progress.dart';
import 'scan_request.dart';
import 'scanner_process.dart';
import 'unfinished_run.dart';

/// What the scan screen shows: idle, folderChosen, scanning, then succeeded,
/// failed, cancelled or refused. Cancelling is the wait for the scanner to
/// exit. Refused means the checks before the scanner failed.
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

/// The checks before the scanner found a problem, so it never started. The
/// user recovers by choosing another folder or output location.
class Refused extends ScanState {
  const Refused(this.folder, this.problem);

  final Directory folder;
  final PreflightProblem problem;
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
typedef RunFolderFactory = Future<Directory> Function(Directory outputRoot);
typedef ReportReader = Future<ReportSummary> Function(String reportJsonPath);

/// Moves the screen through [ScanState]. Each scan gets its own new folder
/// inside [outputRoot], so an earlier report is never overwritten. The root
/// is held in memory only, so the app keeps no history of folders.
class ScanController extends ChangeNotifier {
  ScanController({
    required this.runScan,
    required this._outputRoot,
    this.createRunDir = createRunFolder,
    this.preflight = checkScanInputs,
    this.discardRun = discardUnfinishedRun,
    this.readReport = readReportSummary,
  });

  final ScanRunner runScan;
  final RunFolderFactory createRunDir;
  final Preflight preflight;
  final Future<void> Function(Directory outDir) discardRun;
  final ReportReader readReport;

  ScanState _state = const Idle();
  ScanState get state => _state;

  Directory _outputRoot;

  /// The folder that holds one new folder per run.
  Directory get outputRoot => _outputRoot;

  DropRefusal? _dropRefusal;

  /// Why the last drop was refused, until the next selection. The selection
  /// itself is unchanged.
  DropRefusal? get dropRefusal => _dropRefusal;

  Privacy _privacy = Privacy.hashed;

  /// The level the next scan will use. It is `hashed` at launch and returns
  /// to `hashed` as soon as a scan starts, so every scan is chosen afresh and
  /// nothing is saved between scans or launches.
  Privacy get privacy => _privacy;

  Future<void>? _running;
  Completer<void>? _cancel;

  bool get _busy => _state is Scanning || _state is Cancelling;

  void chooseFolder(Directory folder) {
    if (_busy) return;
    _dropRefusal = null;
    _set(FolderChosen(folder));
  }

  /// A drop selects the folder when it is exactly one folder, and otherwise
  /// leaves the selection as it was and records why.
  Future<void> chooseDropped(List<String> paths) async {
    if (_busy) return;
    switch (await classifyDrop(paths)) {
      case DroppedFolder(:final folder):
        chooseFolder(folder);
      case DropRefused(:final reason):
        if (_busy) return;
        _dropRefusal = reason;
        notifyListeners();
      case DroppedNothing():
        break;
    }
  }

  /// Changes where run folders are made. A refusal about the output location
  /// is cleared, so the user can start again.
  void chooseOutputRoot(Directory root) {
    if (_busy) return;
    _outputRoot = root;
    if (_state case Refused(:final folder, :final problem)
        when !problem.fixesInput) {
      _state = FolderChosen(folder);
    }
    notifyListeners();
  }

  /// Sets the level of the next scan. Ignored while a scan runs.
  void choosePrivacy(Privacy level) {
    if (_busy || level == _privacy) return;
    _privacy = level;
    notifyListeners();
  }

  /// Starts a scan of the chosen folder at the chosen level. A `plain` scan
  /// starts only when [plainConfirmed] says the user confirmed this very
  /// scan; otherwise nothing starts and nothing is created.
  Future<void> start({bool plainConfirmed = false}) {
    if (_privacy == Privacy.plain && !plainConfirmed) return Future.value();
    final folder = switch (_state) {
      FolderChosen(:final folder) ||
      Succeeded(:final folder) ||
      Failed(:final folder) ||
      Refused(:final folder) ||
      Cancelled(:final folder) => folder,
      Idle() || Scanning() || Cancelling() => null,
    };
    if (folder == null) return Future.value();
    return _running = _scan(folder);
  }

  /// Back to a chosen folder with the scan's default settings (`hashed`), so
  /// a scan the scanner rejected can start again. The folder is the only
  /// setting the app keeps besides the level; settings added later reset here.
  void resetToDefaults() {
    final folder = switch (_state) {
      Failed(:final folder) => folder,
      _ => null,
    };
    if (folder == null) return;
    _privacy = Privacy.hashed;
    _set(FolderChosen(folder));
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
    _dropRefusal = null;
    // The level and its confirmation belong to this scan alone.
    final privacy = _privacy;
    _privacy = Privacy.hashed;
    _set(Scanning(folder));
    Directory? outDir;
    var scannerWroteReport = false;
    try {
      final problem = await preflight(folder, _outputRoot);
      if (problem != null) return _set(Refused(folder, problem));
      try {
        outDir = await createRunDir(_outputRoot);
      } on FileSystemException {
        return _set(Refused(folder, PreflightProblem.outputNotWritable));
      }
      final request = ScanRequest(
        input: folder,
        outDir: outDir,
        privacy: privacy,
        confirmPlain: privacy == Privacy.plain,
      );
      final outcome = await runScan(
        request,
        ScanControl(
          reportProgress: (progress) {
            if (_state is Scanning) _set(Scanning(folder, progress));
          },
          cancelled: cancel.future,
        ),
      );
      scannerWroteReport = outcome is ScanSucceeded;
      // A cancelled run is never a result, even when the scanner had already
      // written a complete report before the cancel arrived.
      var next = cancel.isCompleted
          ? Cancelled(folder)
          : await _resultOf(folder, outDir, request, outcome);
      if (cancel.isCompleted) next = Cancelled(folder);
      // A report the scanner finished stays, even when the app cannot show it.
      if (next is Cancelled || !scannerWroteReport) await discardRun(outDir);
      _set(next);
    } on Object {
      // Raw errors can quote local paths, so the UI shows only the failure
      // kind. A report the scanner finished stays, unless the user cancelled.
      if (outDir != null && (cancel.isCompleted || !scannerWroteReport)) {
        await discardRun(outDir);
      }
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
