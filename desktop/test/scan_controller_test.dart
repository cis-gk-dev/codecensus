import 'dart:async';
import 'dart:io';

import 'package:codecensus_desktop/scan/dropped_items.dart';
import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:codecensus_desktop/scan/unfinished_run.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

import 'support.dart';

/// Real folders, real checks and a fake scanner that writes the two report
/// files the real one writes.
void main() {
  late Directory temp;
  late Directory input;
  late Directory root;
  final summary = loadSummary('mixed-small');

  setUp(() {
    temp = Directory.systemTemp.createTempSync('scan-controller-');
    input = Directory(p.join(temp.path, '顧客資料', '案件 A (検証)'))
      ..createSync(recursive: true);
    File(p.join(input.path, 'a.txt')).writeAsStringSync('x');
    root = Directory(p.join(temp.path, 'reports'));
  });
  tearDown(() => temp.deleteSync(recursive: true));

  Future<ScanOutcome> writeReports(ScanRequest request, ScanControl _) async {
    File(p.join(request.outDir.path, reportJsonFileName))
        .writeAsStringSync('{"run":"${p.basename(request.outDir.path)}"}');
    File(p.join(request.outDir.path, reportHtmlFileName))
        .writeAsStringSync('<html></html>');
    return ScanSucceeded(p.join(request.outDir.path, reportJsonFileName));
  }

  ScanController controller(ScanRunner runScan, {ReportReader? readReport}) =>
      ScanController(
        runScan: runScan,
        outputRoot: root,
        readReport: readReport ?? (_) async => summary,
      );

  List<String> runFolders() => root.existsSync()
      ? root.listSync().map((e) => p.basename(e.path)).toList()
      : [];

  group('output folders', () {
    test('two scans of the same folder give two folders, the first '
        'unchanged', () async {
      final c = controller(writeReports);
      c.chooseFolder(input);
      await c.start();
      final first = (c.state as Succeeded).outDir;
      final firstBytes = File(p.join(first.path, reportJsonFileName))
          .readAsBytesSync();

      await c.start();
      final second = (c.state as Succeeded).outDir;

      expect(second.path, isNot(first.path));
      expect(runFolders(), hasLength(2));
      expect(
        File(p.join(first.path, reportJsonFileName)).readAsBytesSync(),
        firstBytes,
      );
      expect(p.dirname(first.path), root.path);
      expect(p.basename(first.path), isNot(contains('顧客資料')));
    });

    test('a scan that fails leaves no folder behind', () async {
      final c = controller((_, _) async => const ScanFailed(1));
      c.chooseFolder(input);
      await c.start();
      expect(c.state, isA<Failed>());
      expect(runFolders(), isEmpty);
    });

    test('a report the app cannot read stays, unmarked', () async {
      final c = controller(
        writeReports,
        readReport: (_) async => throw const FormatException('bad'),
      );
      c.chooseFolder(input);
      await c.start();
      expect(c.state, isA<Failed>());
      final run = Directory(p.join(root.path, runFolders().single));
      expect(run.listSync().map((e) => p.basename(e.path)).toSet(), {
        reportJsonFileName,
        reportHtmlFileName,
      });
    });
  });

  group('cancelling after the scanner finished', () {
    test('while the report is read, the run is marked incomplete', () async {
      final read = Completer<ReportSummary>();
      final reading = Completer<void>();
      final c = controller(
        writeReports,
        readReport: (_) {
          reading.complete();
          return read.future;
        },
      );
      c.chooseFolder(input);
      final started = c.start();
      await reading.future;
      expect(c.state, isA<Scanning>());

      final cancelled = c.cancel();
      read.complete(summary);
      await Future.wait([started, cancelled]);

      expect(c.state, isA<Cancelled>());
      final run = Directory(p.join(root.path, runFolders().single));
      expect(
        File(p.join(run.path, incompleteMarkerFileName)).existsSync(),
        isTrue,
      );
    });

    test(
      'when the scanner reports success anyway, the run is marked',
      () async {
        final running = Completer<void>();
        final c = controller((request, control) async {
          running.complete();
          await control.cancelled;
          return writeReports(request, control);
        });
        c.chooseFolder(input);
        final started = c.start();
        await running.future;

        await c.cancel();
        await started;

        expect(c.state, isA<Cancelled>());
        final run = Directory(p.join(root.path, runFolders().single));
        expect(
          File(p.join(run.path, incompleteMarkerFileName)).existsSync(),
          isTrue,
        );
      },
    );

    test('a cancelled run with no report leaves no folder', () async {
      final running = Completer<void>();
      final c = controller((_, control) async {
        running.complete();
        await control.cancelled;
        return const ScanCancelled();
      });
      c.chooseFolder(input);
      final started = c.start();
      await running.future;
      await c.cancel();
      await started;
      expect(c.state, isA<Cancelled>());
      expect(runFolders(), isEmpty);
    });
  });

  group('checks before the scanner', () {
    test(
      'an output location inside the input is refused, nothing made',
      () async {
        var scans = 0;
        final c = ScanController(
          runScan: (r, ctl) {
            scans++;
            return writeReports(r, ctl);
          },
          outputRoot: Directory(p.join(input.path, 'reports')),
        );
        c.chooseFolder(input);
        await c.start();

        expect(
          c.state,
          isA<Refused>().having(
            (s) => s.problem,
            'problem',
            PreflightProblem.outputInsideInput,
          ),
        );
        expect(scans, 0);
        expect(input.listSync().map((e) => p.basename(e.path)), ['a.txt']);
      },
    );

    test(
      'choosing another output location clears the refusal and scans',
      () async {
        final c = ScanController(
          runScan: writeReports,
          outputRoot: Directory(p.join(input.path, 'reports')),
          readReport: (_) async => summary,
        );
        c.chooseFolder(input);
        await c.start();
        expect(c.state, isA<Refused>());

        c.chooseOutputRoot(root);
        expect(c.state, isA<FolderChosen>());
        await c.start();
        expect(c.state, isA<Succeeded>());
        expect(c.outputRoot.path, root.path);
      },
    );

    test(
      'a refusal about the input stays when only the output changes',
      () async {
        final c = controller(writeReports);
        c.chooseFolder(Directory(p.join(temp.path, 'gone')));
        await c.start();
        expect((c.state as Refused).problem, PreflightProblem.inputMissing);
        c.chooseOutputRoot(Directory(p.join(temp.path, 'elsewhere')));
        expect(c.state, isA<Refused>());
        c.chooseFolder(input);
        expect(c.state, isA<FolderChosen>());
      },
    );

    test('a run folder that cannot be made is an output problem', () async {
      var scans = 0;
      final c = ScanController(
        runScan: (r, ctl) {
          scans++;
          return writeReports(r, ctl);
        },
        outputRoot: root,
        preflight: noPreflight,
        createRunDir: (_) async =>
            throw const FileSystemException('read-only', '/x'),
      );
      c.chooseFolder(input);
      await c.start();
      expect((c.state as Refused).problem, PreflightProblem.outputNotWritable);
      expect(scans, 0);
    });
  });

  group('dropping items', () {
    test('a file is refused and the selection stays', () async {
      final c = controller(writeReports);
      c.chooseFolder(input);
      final file = File(p.join(temp.path, 'x.txt'))..writeAsStringSync('x');
      await c.chooseDropped([file.path]);
      expect(c.dropRefusal, DropRefusal.notAFolder);
      expect((c.state as FolderChosen).folder.path, input.path);
    });

    test('a refusal clears when a folder is selected', () async {
      final c = controller(writeReports);
      await c.chooseDropped([input.path, root.path]);
      expect(c.dropRefusal, DropRefusal.severalItems);
      expect(c.state, isA<Idle>());
      await c.chooseDropped([input.path]);
      expect(c.dropRefusal, isNull);
      expect((c.state as FolderChosen).folder.path, input.path);
    });

    test('a drop during a scan is ignored', () async {
      final release = Completer<void>();
      final running = Completer<void>();
      final c = controller((r, ctl) async {
        running.complete();
        await release.future;
        return writeReports(r, ctl);
      });
      c.chooseFolder(input);
      final started = c.start();
      await running.future;
      await c.chooseDropped([temp.path]);
      expect((c.state as Scanning).folder.path, input.path);
      release.complete();
      await started;
    });
  });
}
