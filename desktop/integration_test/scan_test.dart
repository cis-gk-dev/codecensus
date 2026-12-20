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

import 'package:codecensus_desktop/l10n/app_localizations.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_progress.dart';
import 'package:codecensus_desktop/scan/scan_failure.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_check.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:path/path.dart' as p;

final ja = lookupAppLocalizations(const Locale('ja'));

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

    await tester.tap(find.text(ja.chooseFolder));
    await tester.pump();
    await tester.tap(find.text(ja.startScan));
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

    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('done-view')), findsOneWidget);
    // The full summary is in the details dialog.
    await tester.tap(find.byKey(const ValueKey('show-details')));
    await tester.pumpAndSettle();
    final dialogScroll = find
        .descendant(
          of: find.byKey(const ValueKey('details-dialog')),
          matching: find.byType(Scrollable),
        )
        .first;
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
        scrollable: dialogScroll,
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
      await tester.tap(find.text(ja.chooseFolder));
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
      await tester.tap(find.text(ja.startScan));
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

      await tester.tap(find.text(ja.cancelScan));
      await tester.pump();
      await until(tester, () => controller.state is Cancelled, 'cancelled');
      expect(await tester.runAsync(scannerProcesses), 0);
      expect(find.byKey(const ValueKey('done-view')), findsNothing);
      expect(find.text(ja.scanCancelled), findsOneWidget);
      expectEarlierReportIntact();

      await tester.tap(find.text(ja.startScan));
      await tester.pump();
      await until(
        tester,
        () => controller.state is! Scanning,
        'retry finished',
      );
      expect(controller.state, isA<Succeeded>());
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('done-view')), findsOneWidget);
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

  // The CLI's own exit codes, through the real app and the bundled scanner.
  // Needs a POSIX file system: some cases rely on directory permissions.
  group('failure screens (real scanner)', () {
    late Directory temp;
    late String scannerPath;

    setUp(() {
      temp = Directory.systemTemp.createTempSync('codecensus-exit-');
      scannerPath = bundledScannerPath(Platform.resolvedExecutable);
    });

    tearDown(() {
      Process.runSync('chmod', ['-R', 'u+rwx', temp.path]);
      temp.deleteSync(recursive: true);
    });

    /// A small tree to scan, created in [temp].
    Directory tree(String name) {
      final dir = Directory(p.join(temp.path, name))..createSync();
      File(p.join(dir.path, 'a.py')).writeAsStringSync('print(1)\n');
      return dir;
    }

    /// Runs the app on [folder] to its end. [outDir] and [privacy] replace
    /// the app's defaults, which is how a CLI refusal is provoked.
    Future<ScanController> runApp(
      WidgetTester tester,
      String folder, {
      Directory? outDir,
      Privacy privacy = Privacy.hashed,
    }) async {
      final scanner = ScannerProcess(scannerPath);
      final controller = ScanController(
        runScan: (request, control) => scanner.run(
          ScanRequest(
            input: request.input,
            outDir: request.outDir,
            privacy: privacy,
          ),
          control,
        ),
        outputRoot: Directory.systemTemp,
        // Some tests provoke a CLI refusal that the app's own checks would
        // catch first (an output folder inside the input), so they run the
        // scanner without them.
        preflight: (_, _) async => null,
        createRunDir: (_) async =>
            outDir ?? Directory.systemTemp.createTemp('codecensus-it-'),
      );
      await tester.pumpWidget(
        CodecensusApp(controller: controller, pickFolder: () async => folder),
      );
      await tester.tap(find.text(ja.chooseFolder));
      await tester.pump();
      await tester.tap(find.text(ja.startScan));
      await tester.pump();
      final deadline = DateTime.now().add(const Duration(minutes: 2));
      while (controller.state is Scanning) {
        expect(DateTime.now().isBefore(deadline), isTrue, reason: 'timed out');
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 50)),
        );
        await tester.pump();
      }
      await tester.pumpAndSettle();
      return controller;
    }

    /// Optionally holds the failure screen open (seconds), so it can be
    /// captured by window id: `--dart-define=HOLD_SCREEN_SECONDS=30`.
    Future<void> hold(WidgetTester tester) async {
      const seconds = int.fromEnvironment('HOLD_SCREEN_SECONDS');
      if (seconds > 0) {
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(seconds: seconds)),
        );
      }
    }

    void expectFailure(
      ScanController c,
      ScanFailureKind kind,
      int exitCode,
      String message,
    ) {
      expect(c.state, isA<Failed>());
      final failure = (c.state as Failed).failure;
      expect(failure.kind, kind);
      expect(failure.exitCode, exitCode);
      expect(find.text(message), findsOneWidget);
      expect(find.byKey(const ValueKey('done-view')), findsNothing);
      expect(find.byKey(const ValueKey('failure-view')), findsOneWidget);
      // Raw stderr stays collapsed until asked for.
      expect(find.textContaining('error:'), findsNothing);
    }

    testWidgets('exit 1: plain privacy without --confirm-plain', (
      tester,
    ) async {
      final c = await runApp(tester, tree('in').path, privacy: Privacy.plain);
      expectFailure(
        c,
        ScanFailureKind.scanFailed,
        1,
        '分析に失敗しました。レポートは作成されていません。',
      );
      expect(find.text('もう一度分析する'), findsOneWidget);

      await tester.tap(
        find.descendant(
          of: find.byKey(const ValueKey('failure-details')),
          matching: find.text(ja.failureDetails),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.textContaining('--confirm-plain'), findsOneWidget);
      await hold(tester);
    }, skip: Platform.isWindows);

    testWidgets('exit 1: output folder inside the input with foreign files', (
      tester,
    ) async {
      final input = tree('in');
      final out = Directory(p.join(input.path, 'out'))..createSync();
      File(p.join(out.path, 'notes.txt')).writeAsStringSync('mine');
      final c = await runApp(tester, input.path, outDir: out);
      expectFailure(
        c,
        ScanFailureKind.scanFailed,
        1,
        '分析に失敗しました。レポートは作成されていません。',
      );
      expect(File(p.join(out.path, reportJsonFileName)).existsSync(), isFalse);
    }, skip: Platform.isWindows);

    testWidgets('exit 1: unwritable destination', (tester) async {
      final locked = Directory(p.join(temp.path, 'locked'))..createSync();
      Process.runSync('chmod', ['555', locked.path]);
      final c = await runApp(
        tester,
        tree('in').path,
        outDir: Directory(p.join(locked.path, 'out')),
      );
      expectFailure(
        c,
        ScanFailureKind.scanFailed,
        1,
        '分析に失敗しました。レポートは作成されていません。',
      );
    }, skip: Platform.isWindows || Platform.environment['USER'] == 'root');

    testWidgets('exit 2: a usage error from the scanner itself', (
      tester,
    ) async {
      // A folder argument that clap reads as a flag.
      final c = await runApp(tester, '--not-a-folder');
      expectFailure(
        c,
        ScanFailureKind.usageRejected,
        2,
        'スキャナーが分析の設定を受け付けませんでした。',
      );
      expect(find.text('設定を初期状態に戻す'), findsOneWidget);
    });

    testWidgets('exit 3: an unreadable folder gives a partial report', (
      tester,
    ) async {
      final input = tree('in');
      final locked = Directory(p.join(input.path, 'locked'))..createSync();
      File(p.join(locked.path, 'b.py')).writeAsStringSync('x = 1\n');
      Process.runSync('chmod', ['000', locked.path]);
      final c = await runApp(tester, input.path);

      expect(c.state, isA<Succeeded>());
      final state = c.state as Succeeded;
      expect(state.partial, isTrue);
      expect(state.summary.unreadableDirectories, 1);
      expect(find.byKey(const ValueKey('done-view')), findsOneWidget);
      expect(find.text(ja.partialShort), findsOneWidget);
      expect(
        File(p.join(state.outDir.path, reportHtmlFileName)).existsSync(),
        isTrue,
      );
      await hold(tester);
    }, skip: Platform.isWindows || Platform.environment['USER'] == 'root');
  });
}
