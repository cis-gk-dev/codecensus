import 'dart:io';

import 'package:path/path.dart' as p;

/// File the scanner writes the report to (see `REPORT_FILE_NAME` in the Rust
/// crate).
const reportJsonFileName = 'codecensus-report.json';

/// Prefix of the file the CLI writes a report to before renaming it into
/// place (`REPORT_TEMP_PREFIX` in the Rust crate). Such a file is never a
/// report.
const reportTempPrefix = '.codecensus-report.tmp-';

/// Marker left in an unfinished run's folder when it already holds a report.
const incompleteMarkerFileName = 'codecensus-incomplete.txt';

/// Tidies the folder of a run that did not give a result (cancelled, or the
/// scanner failed), after the scanner exited.
///
/// Removes what the scanner left half-written. A folder without a report is
/// then removed when empty, so a run that gave nothing leaves nothing behind.
/// A folder that does hold a report (killed between the two report writes, or
/// cancelled after the scanner finished) gets [incompleteMarkerFileName] so it
/// is not mistaken for a finished run. Only this folder is touched, and only
/// files the scanner writes. Safe to call twice.
Future<void> discardUnfinishedRun(Directory outDir) async {
  try {
    if (!await outDir.exists()) return;
    await for (final entry in outDir.list(followLinks: false)) {
      if (entry is File &&
          p.basename(entry.path).startsWith(reportTempPrefix)) {
        await entry.delete();
      }
    }
    final hasReport = await File(p.join(outDir.path, reportJsonFileName))
        .exists();
    if (hasReport) {
      await File(p.join(outDir.path, incompleteMarkerFileName)).writeAsString(
        'この分析は完了していません。このフォルダーのレポートは使用しないでください。\n'
        'This run did not finish. Do not use the report in this folder.\n',
      );
    } else {
      await outDir
          .delete(); // non-recursive: fails, and is ignored, unless empty
    }
  } on FileSystemException {
    // Best effort: a cleanup failure must not turn a cancel into an error.
  }
}
