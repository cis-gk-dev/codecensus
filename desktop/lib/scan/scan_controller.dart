import 'dart:io';

import 'package:flutter/foundation.dart';

import 'report_summary.dart';
import 'scan_request.dart';
import 'scanner_process.dart';

/// What the scan screen shows: idle, folderChosen, scanning, then
/// succeeded or failed.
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
  const Scanning(this.folder);

  final Directory folder;
}

class Succeeded extends ScanState {
  const Succeeded(this.folder, this.summary);

  final Directory folder;
  final ReportSummary summary;
}

class Failed extends ScanState {
  const Failed(this.folder);

  final Directory folder;
}

typedef ScanRunner = Future<ScanOutcome> Function(ScanRequest request);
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

  void chooseFolder(Directory folder) {
    if (_state is Scanning) return;
    _set(FolderChosen(folder));
  }

  Future<void> start() async {
    final current = _state;
    final folder = switch (current) {
      FolderChosen(:final folder) ||
      Succeeded(:final folder) ||
      Failed(:final folder) => folder,
      Idle() || Scanning() => null,
    };
    if (folder == null) return;
    _set(Scanning(folder));
    try {
      final outDir = await newOutDir();
      final outcome = await runScan(ScanRequest(input: folder, outDir: outDir));
      switch (outcome) {
        case ScanSucceeded(:final reportJsonPath):
          _set(Succeeded(folder, await readReport(reportJsonPath)));
        case ScanFailed():
          _set(Failed(folder));
      }
    } on Object {
      // The UI shows one generic message; raw errors can quote local paths.
      _set(Failed(folder));
    }
  }

  void _set(ScanState next) {
    _state = next;
    notifyListeners();
  }
}
