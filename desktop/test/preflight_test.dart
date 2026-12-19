import 'dart:io';

import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

void chmod(String mode, String path) {
  if (!Platform.isWindows) Process.runSync('chmod', [mode, path]);
}

void main() {
  late Directory temp;
  late Directory input;
  late Directory output;

  setUp(() {
    temp = Directory.systemTemp.createTempSync('preflight-');
    input = Directory(p.join(temp.path, '顧客資料', '案件 A (検証)'))
      ..createSync(recursive: true);
    File(p.join(input.path, 'a.txt')).writeAsStringSync('x');
    output = Directory(p.join(temp.path, 'reports'));
  });

  tearDown(() {
    // Undo the permission changes below so the temp tree can be deleted.
    if (!Platform.isWindows) {
      Process.runSync('chmod', ['-R', 'u+rwx', temp.path]);
    }
    temp.deleteSync(recursive: true);
  });

  test('a readable folder and a fresh output location pass', () async {
    expect(await checkScanInputs(input, output), isNull);
  });

  test('an input that does not exist is missing', () async {
    final problem = await checkScanInputs(
      Directory(p.join(temp.path, 'nope')),
      output,
    );
    expect(problem, PreflightProblem.inputMissing);
    expect(problem!.fixesInput, isTrue);
  });

  test('a file is not a folder', () async {
    final file = File(p.join(input.path, 'a.txt'));
    expect(
      await checkScanInputs(Directory(file.path), output),
      PreflightProblem.inputNotFolder,
    );
  });

  test('an output location inside the input is refused', () async {
    for (final inside in [
      input.path,
      p.join(input.path, 'reports'),
      p.join(input.path, 'a', 'b', 'c'),
    ]) {
      final problem = await checkScanInputs(input, Directory(inside));
      expect(problem, PreflightProblem.outputInsideInput, reason: inside);
      expect(problem!.fixesInput, isFalse);
    }
  });

  test('refusing an output inside the input creates nothing in it', () async {
    await checkScanInputs(input, Directory(p.join(input.path, 'new', 'deep')));
    expect(input.listSync().map((e) => p.basename(e.path)), ['a.txt']);
  });

  test('a symbolic link to the input does not hide an output inside it', () {
    if (Platform.isWindows) return Future<void>.value();
    final alias = Link(p.join(temp.path, 'alias'))..createSync(input.path);
    return expectLater(
      checkScanInputs(input, Directory(p.join(alias.path, 'out'))),
      completion(PreflightProblem.outputInsideInput),
    );
  });

  test('a sibling whose name starts like the input is outside it', () async {
    final sibling = Directory('${input.path} reports');
    expect(await checkScanInputs(input, sibling), isNull);
  });

  test('an unreadable input is reported', () async {
    if (Platform.isWindows) return;
    final locked = Directory(p.join(temp.path, 'locked'))..createSync();
    chmod('000', locked.path);
    expect(
      await checkScanInputs(locked, output),
      PreflightProblem.inputUnreadable,
    );
  });

  test('an output location that cannot be created is not writable', () async {
    final file = File(p.join(temp.path, 'a-file'))..writeAsStringSync('x');
    expect(
      await checkScanInputs(input, Directory(p.join(file.path, 'reports'))),
      PreflightProblem.outputNotWritable,
    );
  });

  test('a read-only output location is not writable', () async {
    if (Platform.isWindows) return;
    output.createSync();
    chmod('555', output.path);
    expect(
      await checkScanInputs(input, output),
      PreflightProblem.outputNotWritable,
    );
  });

  test('the writability probe leaves nothing behind', () async {
    await checkScanInputs(input, output);
    expect(output.listSync(), isEmpty);
  });
}
