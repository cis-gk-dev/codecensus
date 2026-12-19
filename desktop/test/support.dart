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

/// A stand-in scanner: a shell script that writes the report files into the
/// `--out` folder (`$4`), prints [stderrText] and exits with [exitCode], or
/// kills itself with SIGKILL when [killSelf]. [reportJson] is the file copied
/// to `codecensus-report.json`; null writes none.
String writeFakeScanner(
  Directory dir, {
  int exitCode = 0,
  String? reportJson,
  bool html = true,
  String stderrText = '',
  bool killSelf = false,
}) {
  final path = p.join(dir.path, 'fake-codecensus');
  File(path).writeAsStringSync('''#!/bin/sh
mkdir -p "\$4"
${reportJson == null ? '' : "cp '$reportJson' \"\$4/codecensus-report.json\""}
${html ? "echo '<html></html>' > \"\$4/codecensus-report.html\"" : ''}
cat >&2 <<'STDERR'
$stderrText
STDERR
${killSelf ? 'kill -9 \$\$' : ''}
exit $exitCode
''');
  Process.runSync('chmod', ['+x', path]);
  return path;
}

/// Writes [report] as JSON into [dir] and returns the path.
String writeReport(Directory dir, Map<String, Object?> report) {
  final path = p.join(dir.path, 'source-report.json');
  File(path).writeAsStringSync(jsonEncode(report));
  return path;
}
