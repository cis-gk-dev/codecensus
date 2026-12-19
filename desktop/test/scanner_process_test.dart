import 'dart:async';
import 'dart:io';

import 'package:codecensus_desktop/scan/unfinished_run.dart';
import 'package:codecensus_desktop/scan/scan_progress.dart';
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

    /// Runs [scanner] to its end, with a cancel that never fires.
    Future<(ScanOutcome, List<ScanProgress>)> runToEnd(
      ScannerProcess scanner,
    ) async {
      final seen = <ScanProgress>[];
      final outcome = await scanner
          .run(
            request(),
            ScanControl(
              reportProgress: seen.add,
              cancelled: Completer<void>().future,
            ),
          )
          .timeout(const Duration(seconds: 30));
      return (outcome, seen);
    }

    final posix = Platform.isWindows ? 'needs /bin/sh' : null;

    test('finishes when the scanner floods stdout and stderr', () async {
      final outcome = (await runToEnd(ScannerProcess(fakeScanner(exit: 0)))).$1;
      expect(outcome, isA<ScanSucceeded>());
      expect(
        (outcome as ScanSucceeded).reportJsonPath,
        p.join(temp.path, 'out', reportJsonFileName),
      );
    }, skip: posix);

    test('reports a failure exit code', () async {
      final (outcome, _) = await runToEnd(
        ScannerProcess(fakeScanner(exit: 1, floodBytes: 1024)),
      );
      expect(outcome, isA<ScanFailed>());
      expect((outcome as ScanFailed).exitCode, 1);
    }, skip: posix);

    test('exit 3 (report written, partial coverage) is a success', () async {
      final (outcome, _) = await runToEnd(
        ScannerProcess(fakeScanner(exit: 3, floodBytes: 1024)),
      );
      expect(outcome, isA<ScanSucceeded>());
    }, skip: posix);

    test('reports a missing scanner as failed without an exit code', () async {
      final (outcome, _) = await runToEnd(
        ScannerProcess(p.join(temp.path, 'does-not-exist')),
      );
      expect(outcome, isA<ScanFailed>());
      expect((outcome as ScanFailed).exitCode, isNull);
    });

    /// A scanner that writes [stderrText] verbatim and exits 0.
    String stderrScanner(String stderrText) {
      final path = p.join(temp.path, 'stderr-codecensus');
      File(path).writeAsStringSync("""#!/bin/sh
cat >&2 <<'STDERR'
$stderrText
STDERR
exit 0
""");
      Process.runSync('chmod', ['+x', path]);
      return path;
    }

    // Real `codecensus scan` stderr for an 18780-file folder (paths dropped).
    const realStderr = """scanning 1 root(s)
progress: 1916/18780 files scanned
progress: 7828/18780 files scanned
progress: 13786/18780 files scanned
progress: 18780/18780 files scanned
scanned 18780 files (18360 counted, 420 skipped, 0 failed), 180300 lines of code; wrote report.json and report.html""";

    group('progress never decides the outcome', () {
      final cases = <String, (String, List<ScanProgress>)>{
        'real CLI stderr': (
          realStderr,
          const [
            ProgressCounted(1916, 18780),
            ProgressCounted(7828, 18780),
            ProgressCounted(13786, 18780),
            ProgressCounted(18780, 18780),
          ],
        ),
        'a garbled line': (
          'progress: 12/ files scanned\nprogress: ÿ//\nprogress: 5/10 files scanned',
          const [ProgressCounted(5, 10)],
        ),
        'no progress lines': ('scanning 1 root(s)\nscanned 3 files', const []),
        'a root 1/2 prefixed line': (
          'progress: root 1/2: 3/10 files scanned',
          const [ProgressCounted(3, 10)],
        ),
      };
      for (final MapEntry(key: name, value: (text, expected))
          in cases.entries) {
        test('$name: succeeds, progress as parsed', () async {
          final (outcome, seen) = await runToEnd(
            ScannerProcess(stderrScanner(text)),
          );
          expect(outcome, isA<ScanSucceeded>());
          expect(seen, expected);
        }, skip: posix);
      }
    });

    group('cancel', () {
      /// A scanner that records its pid, leaves a half-written report file
      /// and then never ends. [trapTerm] makes it ignore SIGTERM.
      String endlessScanner({bool trapTerm = false, bool withReport = false}) {
        final path = p.join(temp.path, 'endless-codecensus');
        File(path).writeAsStringSync("""#!/bin/sh
mkdir -p "\$4"
: > "\$4/${reportTempPrefix}0123"
${withReport ? 'echo {} > "\$4/$reportJsonFileName"' : ''}
echo 'progress: 1/9 files scanned' >&2
echo \$\$ > "${temp.path}/pid.tmp"
mv "${temp.path}/pid.tmp" "${temp.path}/pid"
${trapTerm ? "trap '' TERM; while true; do sleep 1; done" : 'exec sleep 600'}
""");
        Process.runSync('chmod', ['+x', path]);
        return path;
      }

      Future<int> startedPid() async {
        final pidFile = File(p.join(temp.path, 'pid'));
        while (!pidFile.existsSync()) {
          await Future<void>.delayed(const Duration(milliseconds: 20));
        }
        return int.parse(pidFile.readAsStringSync().trim());
      }

      bool alive(int pid) => Process.killPid(pid, ProcessSignal.sigcont);

      Future<(ScanOutcome, int)> cancelOnce(ScannerProcess scanner) async {
        final cancel = Completer<void>();
        final seen = <ScanProgress>[];
        final run = scanner.run(
          request(),
          ScanControl(reportProgress: seen.add, cancelled: cancel.future),
        );
        final pid = await startedPid().timeout(const Duration(seconds: 10));
        while (seen.isEmpty) {
          await Future<void>.delayed(const Duration(milliseconds: 20));
        }
        cancel.complete();
        return (await run.timeout(const Duration(seconds: 15)), pid);
      }

      test('kills a scanner that never ends and awaits its exit', () async {
        final (outcome, pid) = await cancelOnce(
          ScannerProcess(endlessScanner()),
        );
        expect(outcome, isA<ScanCancelled>());
        expect(alive(pid), isFalse);
        expect(
          Directory(p.join(temp.path, 'out')).existsSync(),
          isFalse,
          reason: 'no report: the run folder is removed with its temp file',
        );
      }, skip: posix);

      test('kills outright a scanner that ignores the stop signal', () async {
        final (outcome, pid) = await cancelOnce(
          ScannerProcess(
            endlessScanner(trapTerm: true),
            killGrace: const Duration(milliseconds: 200),
          ),
        );
        expect(outcome, isA<ScanCancelled>());
        expect(alive(pid), isFalse);
      }, skip: posix);

      test('marks a run that already holds a report as incomplete', () async {
        final (outcome, _) = await cancelOnce(
          ScannerProcess(endlessScanner(withReport: true)),
        );
        expect(outcome, isA<ScanCancelled>());
        final out = p.join(temp.path, 'out');
        expect(
          File(p.join(out, incompleteMarkerFileName)).existsSync(),
          isTrue,
        );
        expect(
          Directory(out).listSync().map((e) => p.basename(e.path)),
          isNot(contains(startsWith(reportTempPrefix))),
        );
      }, skip: posix);

      test('leaves an earlier run in another folder untouched', () async {
        final earlier = Directory(p.join(temp.path, 'earlier'))..createSync();
        final report = File(p.join(earlier.path, reportJsonFileName))
          ..writeAsStringSync('{"earlier":true}');
        final before = report.readAsBytesSync();
        await cancelOnce(ScannerProcess(endlessScanner(withReport: true)));
        expect(report.readAsBytesSync(), before);
        expect(earlier.listSync(), hasLength(1));
      }, skip: posix);
    });
  });
}
