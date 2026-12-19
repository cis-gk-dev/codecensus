// Drives the real app with the scanner bundled inside it and compares what
// the screen shows with a report the CLI wrote for the same folder.
//
//   cargo build
//   cargo run -- scan fixtures/mixed-small --out "$OUT"
//   flutter test integration_test -d macos \
//     --dart-define=FIXTURE_DIR="$PWD/../fixtures/mixed-small" \
//     --dart-define=CLI_REPORT="$OUT/codecensus-report.json" \
//     --dart-define=LARGE_DIR="$(tool/make_large_fixture.sh)"
//
// LARGE_DIR is a folder that takes the scanner several seconds; the cancel
// tests need it to still be running when they press cancel.
import 'dart:convert';
import 'dart:async';
import 'dart:io';
import 'dart:ui' show AppExitResponse;

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_progress.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_check.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:path/path.dart' as p;

const fixtureDir = String.fromEnvironment('FIXTURE_DIR');
const cliReport = String.fromEnvironment('CLI_REPORT');
const largeDir = String.fromEnvironment('LARGE_DIR');

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('bundled scanner passes the startup version check', (
    tester,
  ) async {
    expect(cliReport, isNotEmpty, reason: 'pass --dart-define=CLI_REPORT');
    final built = ReportSummary.fromJson(
      jsonDecode(File(cliReport).readAsStringSync()),
    ).collectorVersion;
    final scannerPath = bundledScannerPath(Platform.resolvedExecutable);
    expect(
      await bundledScannerMatches(scannerPath, expectedVersion: built),
      isTrue,
    );
    expect(
      await bundledScannerMatches(scannerPath, expectedVersion: '$built-other'),
      isFalse,
    );
  });

  testWidgets('bundled scanner shows the same totals as the CLI', (
    tester,
  ) async {
    expect(fixtureDir, isNotEmpty, reason: 'pass --dart-define=FIXTURE_DIR');
    expect(cliReport, isNotEmpty, reason: 'pass --dart-define=CLI_REPORT');

    final scannerPath = bundledScannerPath(Platform.resolvedExecutable);
    expect(File(scannerPath).existsSync(), isTrue, reason: scannerPath);

    final controller = ScanController(
      runScan: ScannerProcess(scannerPath).run,
      outputRoot: Directory.systemTemp.createTempSync('codecensus-it-out-'),
    );
    await tester.pumpWidget(
      CodecensusApp(controller: controller, pickFolder: () async => fixtureDir),
    );

    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();

    final deadline = DateTime.now().add(const Duration(minutes: 2));
    while (controller.state is! Succeeded && controller.state is! Failed) {
      expect(DateTime.now().isBefore(deadline), isTrue, reason: 'timed out');
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 100)),
      );
      await tester.pump();
    }
    expect(controller.state, isA<Succeeded>());

    final cli = ReportSummary.fromJson(
      jsonDecode(File(cliReport).readAsStringSync()),
    );
    final shown = (controller.state as Succeeded).summary;
    expect(shown.filesTotal, cli.filesTotal);
    expect(shown.parsed, cli.parsed);
    expect(shown.countedOnly, cli.countedOnly);
    expect(shown.skipped, cli.skipped);
    expect(shown.failed, cli.failed);
    expect(shown.inventoryTotals, cli.inventoryTotals);
    expect(shown.languages, cli.languages);
    expect(shown.generated, cli.generated);
    expect(shown.vendored, cli.vendored);
    expect(shown.privacy, cli.privacy);
    expect(shown.collectorVersion, cli.collectorVersion);
    expect(shown.schemaVersion, cli.schemaVersion);

    for (final text in [
      'スキャナーのバージョン: ${cli.collectorVersion}',
      'レポート形式のバージョン: ${cli.schemaVersion}',
      'プライバシー設定: ${cli.privacy.cliValue}',
      'ファイル総数: ${cli.filesTotal}件',
      '詳細に分析したファイル: ${cli.parsed}件',
      '行数などの集計のみのファイル: ${cli.countedOnly}件',
    ]) {
      await tester.scrollUntilVisible(
        find.text(text),
        200,
        scrollable: find.byType(Scrollable).first,
      );
      expect(find.text(text), findsOneWidget);
    }
    final outDir = (controller.state as Succeeded).outDir;
    expect(File('${outDir.path}/$reportHtmlFileName').existsSync(), isTrue);
  });
  group('cancel', () {
    late String scannerPath;
    late ScanController controller;
    late Directory earlierDir;
    late List<int> earlierReportBytes;

    Future<void> until(
      WidgetTester tester,
      bool Function() done,
      String what,
    ) async {
      final deadline = DateTime.now().add(const Duration(minutes: 2));
      while (!done()) {
        expect(DateTime.now().isBefore(deadline), isTrue, reason: what);
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 50)),
        );
        await tester.pump();
      }
    }

    /// How many processes run the bundled scanner binary.
    Future<int> scannerProcesses() async {
      final result = Platform.isWindows
          ? await Process.run('tasklist', [
              '/FI',
              'IMAGENAME eq codecensus.exe',
              '/NH',
            ])
          : await Process.run('pgrep', ['-f', scannerPath]);
      final out = '${result.stdout}';
      return Platform.isWindows
          ? RegExp('codecensus.exe').allMatches(out).length
          : out.trim().isEmpty
          ? 0
          : out.trim().split('\n').length;
    }

    Future<void> pumpApp(WidgetTester tester) async {
      await tester.pumpWidget(
        CodecensusApp(controller: controller, pickFolder: () async => largeDir),
      );
      await tester.tap(find.text('分析するフォルダーを選択'));
      await tester.pump();
    }

    setUp(() async {
      expect(largeDir, isNotEmpty, reason: 'pass --dart-define=LARGE_DIR');
      scannerPath = bundledScannerPath(Platform.resolvedExecutable);
      // An earlier valid report in another folder.
      earlierDir = await Directory.systemTemp.createTemp('codecensus-earlier-');
      final earlier = await ScannerProcess(scannerPath).run(
        ScanRequest(input: Directory(fixtureDir), outDir: earlierDir),
        ScanControl(
          reportProgress: (_) {},
          cancelled: Completer<void>().future,
        ),
      );
      expect(earlier, isA<ScanSucceeded>());
      earlierReportBytes = File(p.join(earlierDir.path, reportJsonFileName))
          .readAsBytesSync();
      controller = ScanController(
        runScan: ScannerProcess(scannerPath).run,
        outputRoot: Directory.systemTemp.createTempSync('codecensus-it-out-'),
      );
    });

    tearDown(() => earlierDir.deleteSync(recursive: true));

    Future<void> startAndWaitForRisingCount(WidgetTester tester) async {
      await tester.tap(find.text('分析を開始'));
      await tester.pump();
      final counts = <int>{};
      await until(tester, () {
        final state = controller.state;
        if (state is Scanning && state.progress is ProgressCounted) {
          counts.add((state.progress as ProgressCounted).done);
        }
        expect(
          state,
          isA<Scanning>(),
          reason: 'scan ended before it could be cancelled',
        );
        return counts.length >= 2;
      }, 'two distinct progress counts');
      expect(find.byKey(const ValueKey('scan-progress')), findsOneWidget);
    }

    void expectEarlierReportIntact() {
      expect(
        File(p.join(earlierDir.path, reportJsonFileName)).readAsBytesSync(),
        earlierReportBytes,
      );
    }

    testWidgets('cancel leaves no scanner running; a retry completes', (
      tester,
    ) async {
      await pumpApp(tester);
      await startAndWaitForRisingCount(tester);
      expect(await tester.runAsync(scannerProcesses), 1);

      await tester.tap(find.text('分析を中止'));
      await tester.pump();
      await until(tester, () => controller.state is Cancelled, 'cancelled');
      expect(await tester.runAsync(scannerProcesses), 0);
      expect(find.text('分析結果'), findsNothing);
      expectEarlierReportIntact();

      await tester.tap(find.text('分析を開始'));
      await tester.pump();
      await until(
        tester,
        () => controller.state is! Scanning,
        'retry finished',
      );
      expect(controller.state, isA<Succeeded>());
      expect(find.text('分析結果'), findsOneWidget);
      expect(await tester.runAsync(scannerProcesses), 0);
      expectEarlierReportIntact();
    });

    testWidgets('closing the window mid-scan leaves no scanner running', (
      tester,
    ) async {
      await pumpApp(tester);
      await startAndWaitForRisingCount(tester);
      expect(await tester.runAsync(scannerProcesses), 1);

      final response = await tester.runAsync(
        WidgetsBinding.instance.handleRequestAppExit,
      );
      expect(response, AppExitResponse.exit);
      expect(await tester.runAsync(scannerProcesses), 0);
      expect(controller.state, isA<Cancelled>());
      expectEarlierReportIntact();
    });
  });
}
