import 'dart:io';

import 'package:codecensus_desktop/scan/unfinished_run.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

void main() {
  late Directory temp;
  setUp(() => temp = Directory.systemTemp.createTempSync('cancelled-run-'));
  tearDown(() => temp.deleteSync(recursive: true));

  test('removes a folder that holds only a half-written temp file', () async {
    final out = Directory(p.join(temp.path, 'run'))..createSync();
    File(p.join(out.path, '${reportTempPrefix}ab12')).writeAsStringSync('{');
    await discardUnfinishedRun(out);
    expect(out.existsSync(), isFalse);
  });

  test('keeps a folder with other files and removes only temp files', () async {
    final out = Directory(p.join(temp.path, 'run'))..createSync();
    File(p.join(out.path, '${reportTempPrefix}ab12')).writeAsStringSync('{');
    File(p.join(out.path, 'notes.txt')).writeAsStringSync('mine');
    await discardUnfinishedRun(out);
    expect(out.listSync().map((e) => p.basename(e.path)), ['notes.txt']);
  });

  test('marks a folder that holds a report, and is idempotent', () async {
    final out = Directory(p.join(temp.path, 'run'))..createSync();
    File(p.join(out.path, reportJsonFileName)).writeAsStringSync('{}');
    await discardUnfinishedRun(out);
    await discardUnfinishedRun(out);
    expect(out.listSync().map((e) => p.basename(e.path)).toSet(), {
      reportJsonFileName,
      incompleteMarkerFileName,
    });
  });

  test('a missing folder is not an error', () async {
    await discardUnfinishedRun(Directory(p.join(temp.path, 'nope')));
  });
}
