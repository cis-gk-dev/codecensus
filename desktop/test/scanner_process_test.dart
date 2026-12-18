import 'dart:io';

import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

void main() {
  group('arguments', () {
    test('builds the scan command with the hashed default', () {
      final request = ScanRequest(
        input: Directory('/data/顧客資料/案件 A (検証)'),
        outDir: Directory('/out/run-1'),
      );
      expect(ScannerProcess.arguments(request), [
        'scan',
        '/data/顧客資料/案件 A (検証)',
        '--out',
        '/out/run-1',
        '--privacy',
        'hashed',
      ]);
    });

    test('maps each privacy level to its CLI value', () {
      expect(Privacy.values.map((v) => v.cliValue), [
        'aggregate',
        'hashed',
        'plain',
      ]);
    });
  });

  group('bundledScannerPath', () {
    test('macOS: Helpers folder inside the bundle', () {
      expect(
        bundledScannerPath(
          '/Applications/Codecensus.app/Contents/MacOS/codecensus_desktop',
          windows: false,
        ),
        '/Applications/Codecensus.app/Contents/Helpers/codecensus',
      );
    });

    test('Windows: next to the app executable', () {
      expect(
        bundledScannerPath(
          r'C:\Program Files\Codecensus\codecensus_desktop.exe',
          windows: true,
        ),
        r'C:\Program Files\Codecensus\codecensus.exe',
      );
    });
  });

  group('run', () {
    late Directory temp;

    setUp(() => temp = Directory.systemTemp.createTempSync('scanner-test-'));
    tearDown(() => temp.deleteSync(recursive: true));

    /// A stand-in scanner: a shell script that floods both pipes (far beyond
    /// a pipe buffer), writes a report into `--out` and exits with [exit].
    String fakeScanner({required int exit, int floodBytes = 8 * 1024 * 1024}) {
      final path = p.join(temp.path, 'fake-codecensus');
      File(path).writeAsStringSync('''#!/bin/sh
# \$1=scan \$2=folder \$3=--out \$4=dir \$5=--privacy \$6=level
head -c $floodBytes /dev/zero >&2
head -c $floodBytes /dev/zero
mkdir -p "\$4"
echo '{}' > "\$4/$reportJsonFileName"
exit $exit
''');
      Process.runSync('chmod', ['+x', path]);
      return path;
    }

    ScanRequest request() => ScanRequest(
      input: Directory(p.join(temp.path, 'in')),
      outDir: Directory(p.join(temp.path, 'out')),
    );

    final posix = Platform.isWindows ? 'needs /bin/sh' : null;

    test('finishes when the scanner floods stdout and stderr', () async {
      final outcome = await ScannerProcess(fakeScanner(exit: 0))
          .run(request())
          .timeout(const Duration(seconds: 30));
      expect(outcome, isA<ScanSucceeded>());
      expect(
        (outcome as ScanSucceeded).reportJsonPath,
        p.join(temp.path, 'out', reportJsonFileName),
      );
    }, skip: posix);

    test('reports a non-zero exit code', () async {
      final outcome = await ScannerProcess(
        fakeScanner(exit: 3, floodBytes: 1024),
      ).run(request());
      expect(outcome, isA<ScanFailed>());
      expect((outcome as ScanFailed).exitCode, 3);
    }, skip: posix);

    test('reports a missing scanner as failed without an exit code', () async {
      final outcome = await ScannerProcess(p.join(temp.path, 'does-not-exist'))
          .run(request());
      expect(outcome, isA<ScanFailed>());
      expect((outcome as ScanFailed).exitCode, isNull);
    });
  });
}
