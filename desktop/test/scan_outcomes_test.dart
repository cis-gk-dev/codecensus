// Every way a scan can end, through the real ScannerProcess and
// ScanController with a fake scanner script standing in for the CLI. The
// exit codes are the CLI's: 0 complete, 1 failure with no report, 2 clap usage
// error, 3 report written with partial coverage (src/main.rs).
import 'dart:io';

import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_failure.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

import 'support.dart';

void main() {
  final posix = Platform.isWindows ? 'needs /bin/sh' : null;
  late Directory temp;

  setUp(() => temp = Directory.systemTemp.createTempSync('outcomes-test-'));
  tearDown(() => temp.deleteSync(recursive: true));

  String validReport() => writeReport(temp, loadReport('mixed-small'));

  Future<ScanState> scan(String scanner) async {
    final c = ScanController(
      runScan: ScannerProcess(scanner).run,
      outputRoot: temp,
      createRunDir: (_) async => Directory(p.join(temp.path, 'out')),
      preflight: noPreflight,
    )..chooseFolder(Directory(p.join(temp.path, 'in')));
    await c.start();
    return c.state;
  }

  Matcher failedWith(ScanFailureKind kind, {int? exitCode}) => isA<Failed>()
      .having((s) => s.failure.kind, 'kind', kind)
      .having((s) => s.failure.exitCode, 'exitCode', exitCode);

  group('report written', () {
    test('exit 0 with both files is a complete result', () async {
      final state = await scan(
        writeFakeScanner(temp, reportJson: validReport()),
      );
      expect(
        state,
        isA<Succeeded>().having((s) => s.partial, 'partial', false),
      );
    }, skip: posix);

    test('exit 3 is a partial result that still loads', () async {
      final state = await scan(
        writeFakeScanner(temp, exitCode: 3, reportJson: validReport()),
      );
      expect(state, isA<Succeeded>().having((s) => s.partial, 'partial', true));
    }, skip: posix);

    test('exit 0 without the JSON is a missing report', () async {
      final state = await scan(writeFakeScanner(temp));
      expect(state, failedWith(ScanFailureKind.reportMissing));
    }, skip: posix);

    test('exit 0 without the HTML is a missing report', () async {
      final state = await scan(
        writeFakeScanner(temp, reportJson: validReport(), html: false),
      );
      expect(state, failedWith(ScanFailureKind.reportMissing));
    }, skip: posix);

    test('exit 3 without the JSON is a missing report', () async {
      final state = await scan(writeFakeScanner(temp, exitCode: 3));
      expect(state, failedWith(ScanFailureKind.reportMissing));
    }, skip: posix);

    test('exit 0 with malformed JSON is an unreadable report', () async {
      final bad = p.join(temp.path, 'bad.json');
      File(bad).writeAsStringSync('{ "meta": ');
      final state = await scan(writeFakeScanner(temp, reportJson: bad));
      expect(state, failedWith(ScanFailureKind.reportUnreadable));
    }, skip: posix);

    test('exit 0 with an incompatible schema_version', () async {
      final report = loadReport('mixed-small');
      (report['meta']! as Map<String, Object?>)['schema_version'] = '1.0.0';
      final state = await scan(
        writeFakeScanner(temp, reportJson: writeReport(temp, report)),
      );
      expect(state, failedWith(ScanFailureKind.reportIncompatible));
    }, skip: posix);

    test('exit 0 with a different privacy level than requested', () async {
      final report = loadReport('mixed-small');
      (report['meta']! as Map<String, Object?>)['privacy'] = 'plain';
      final state = await scan(
        writeFakeScanner(temp, reportJson: writeReport(temp, report)),
      );
      expect(state, failedWith(ScanFailureKind.privacyMismatch));
    }, skip: posix);
  });

  group('no report', () {
    test('exit 1: failure', () async {
      final state = await scan(writeFakeScanner(temp, exitCode: 1));
      expect(state, failedWith(ScanFailureKind.scanFailed, exitCode: 1));
    }, skip: posix);

    test('exit 2: usage error', () async {
      final state = await scan(writeFakeScanner(temp, exitCode: 2));
      expect(state, failedWith(ScanFailureKind.usageRejected, exitCode: 2));
    }, skip: posix);

    test('another exit code is an unexpected exit', () async {
      final state = await scan(writeFakeScanner(temp, exitCode: 42));
      expect(state, failedWith(ScanFailureKind.unexpectedExit, exitCode: 42));
    }, skip: posix);

    test('a killed scanner is an unexpected exit, not a cancel', () async {
      final state = await scan(writeFakeScanner(temp, killSelf: true));
      expect(state, failedWith(ScanFailureKind.unexpectedExit, exitCode: -9));
    }, skip: posix);

    test('a missing executable never starts', () async {
      final state = await scan(p.join(temp.path, 'does-not-exist'));
      expect(state, failedWith(ScanFailureKind.scannerMissing));
    });

    test('a file that is not executable never starts', () async {
      final path = p.join(temp.path, 'not-executable');
      File(path).writeAsStringSync('#!/bin/sh\nexit 0\n');
      final state = await scan(path);
      expect(state, failedWith(ScanFailureKind.scannerMissing));
    }, skip: posix);
  });

  group('stderr', () {
    test('keeps a bounded tail without progress lines', () async {
      final lines = [
        for (var i = 1; i <= 200; i++) 'progress: $i/200 files scanned',
        for (var i = 1; i <= 100; i++) 'detail line $i',
        'error: the last line',
      ];
      final state = await scan(
        writeFakeScanner(temp, exitCode: 1, stderrText: lines.join('\n')),
      );
      final tail = (state as Failed).failure.stderrTail;
      expect(tail, hasLength(StderrTail().bufferedLines));
      expect(tail.last, 'error: the last line');
      expect(tail.first, 'detail line 62');
      expect(tail, isNot(contains(startsWith('progress:'))));
    }, skip: posix);

    test('is written nowhere by the app', () async {
      await scan(
        writeFakeScanner(
          temp,
          exitCode: 1,
          stderrText: 'error: secret-marker /Users/someone/client',
        ),
      );
      for (final file in temp.listSync(recursive: true).whereType<File>()) {
        if (p.basename(file.path) == 'fake-codecensus') continue;
        expect(
          file.readAsStringSync(),
          isNot(contains('secret-marker')),
          reason: file.path,
        );
      }
    }, skip: posix);
  });

  test('after a failure the earlier scan is not shown', () async {
    var scanner = writeFakeScanner(temp, reportJson: validReport());
    final c = ScanController(
      runScan: (request, control) =>
          ScannerProcess(scanner).run(request, control),
      outputRoot: temp,
      createRunDir: (_) async => Directory(p.join(temp.path, 'out')),
      preflight: noPreflight,
    )..chooseFolder(Directory(p.join(temp.path, 'in')));
    await c.start();
    expect(c.state, isA<Succeeded>());

    scanner = writeFakeScanner(temp, exitCode: 1);
    await c.start();
    expect(c.state, isA<Failed>());
    expect(c.state, isNot(isA<Succeeded>()));
  }, skip: posix);

  test('resetToDefaults returns a failed scan to its folder', () async {
    final c = ScanController(
      runScan: ScannerProcess(writeFakeScanner(temp, exitCode: 2)).run,
      outputRoot: temp,
      createRunDir: (_) async => Directory(p.join(temp.path, 'out')),
      preflight: noPreflight,
    )..chooseFolder(Directory(p.join(temp.path, 'in')));
    await c.start();
    expect(c.state, isA<Failed>());
    c.resetToDefaults();
    expect(
      c.state,
      isA<FolderChosen>().having(
        (s) => s.folder.path,
        'folder',
        endsWith('in'),
      ),
    );
  }, skip: posix);
}
