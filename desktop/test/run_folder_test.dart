import 'dart:io';

import 'package:codecensus_desktop/scan/run_folder.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

void main() {
  late Directory temp;
  setUp(() => temp = Directory.systemTemp.createTempSync('run-folder-'));
  tearDown(() => temp.deleteSync(recursive: true));

  final shape = RegExp(r'^codecensus-\d{8}-\d{6}-\w+$');
  final fixedNow = DateTime(2026, 12, 19, 15, 30, 12);

  test('makes a new folder named from the time, creating the root', () async {
    final root = Directory(p.join(temp.path, 'a', 'b'));
    final run = await createRunFolder(root, now: () => fixedNow);
    expect(run.existsSync(), isTrue);
    expect(p.dirname(run.path), root.path);
    expect(p.basename(run.path), startsWith('codecensus-20261219-153012-'));
    expect(p.basename(run.path), matches(shape));
  });

  test(
    'two runs in the same second get two folders, first untouched',
    () async {
      final first = await createRunFolder(temp, now: () => fixedNow);
      File(p.join(first.path, 'codecensus-report.json'))
          .writeAsStringSync('one');
      final second = await createRunFolder(temp, now: () => fixedNow);
      expect(second.path, isNot(first.path));
      expect(
        File(p.join(first.path, 'codecensus-report.json')).readAsStringSync(),
        'one',
      );
      expect(second.listSync(), isEmpty);
    },
  );
}
