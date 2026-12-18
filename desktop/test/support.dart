import 'dart:convert';
import 'dart:io';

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
