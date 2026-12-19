import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:path/path.dart' as p;

/// Real scanner reports under `test/data`, cut down to what the summary
/// reads. `tool/gen_summary_reports.sh` regenerates them.
const reportNames = ['mixed-small', 'js-app', 'locale-japanese', 'omissions'];

Map<String, Object?> loadReport(String name) =>
    jsonDecode(File(p.join('test', 'data', '$name.json')).readAsStringSync())
        as Map<String, Object?>;

ReportSummary loadSummary(String name) =>
    ReportSummary.fromJson(loadReport(name));

/// Controller pieces that touch no real folder: the run folder is always
/// `/out` and every check passes.
Future<Directory> fakeRunDir(Directory outputRoot) async => Directory('/out');
Future<PreflightProblem?> noPreflight(Directory input, Directory root) async =>
    null;

/// The widget tests' fake clock does not run real file I/O.
Future<void> noDiscard(Directory outDir) async {}
