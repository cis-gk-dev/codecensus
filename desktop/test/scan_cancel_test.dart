import 'dart:async';
import 'dart:io';
import 'dart:ui' show AppExitResponse;

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_progress.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'support.dart';

final summary = loadSummary('mixed-small');

ScanController controller(ScanRunner runScan) => ScanController(
  runScan: runScan,
  outputRoot: Directory('/out-root'),
  createRunDir: fakeRunDir,
  preflight: noPreflight,
  discardRun: noDiscard,
  readReport: (_) async => summary,
);

/// A scanner that never ends on its own: it ends when told to stop.
Future<ScanOutcome> endless(ScanRequest _, ScanControl control) async {
  await control.cancelled;
  return const ScanCancelled();
}

Future<void> pumpAndStart(WidgetTester tester, ScanController c) async {
  await tester.pumpWidget(
    CodecensusApp(controller: c, pickFolder: () async => '/data/案件'),
  );
  await tester.tap(find.text('分析するフォルダーを選択'));
  await tester.pump();
  await tester.ensureVisible(find.text('分析を開始'));
  await tester.pump();
  await tester.tap(find.text('分析を開始'));
  await tester.pump();
}

void main() {
  testWidgets('shows a rising count once progress lines arrive', (
    tester,
  ) async {
    late ScanControl seen;
    final c = controller((_, control) {
      seen = control;
      return Completer<ScanOutcome>().future;
    });
    await pumpAndStart(tester, c);
    expect(find.text('分析中'), findsOneWidget);
    expect(find.byType(CircularProgressIndicator), findsOneWidget);
    expect(find.byKey(const ValueKey('scan-progress')), findsNothing);

    seen.reportProgress(const ProgressCounted(1916, 18780));
    await tester.pump();
    expect(find.text('1,916 / 18,780 ファイル'), findsOneWidget);

    seen.reportProgress(const ProgressCounted(7828, 18780));
    await tester.pump();
    expect(find.text('7,828 / 18,780 ファイル'), findsOneWidget);
    expect(find.byType(CircularProgressIndicator), findsOneWidget);
    expect(c.state, isA<Scanning>());
  });

  testWidgets('cancel waits for the scanner, shows no result, allows a retry', (
    tester,
  ) async {
    final exit = Completer<void>();
    var runs = 0;
    final c = controller((request, control) async {
      if (++runs > 1) return const ScanSucceeded('/out/report.json');
      await control.cancelled;
      await exit.future;
      return const ScanCancelled();
    });
    await pumpAndStart(tester, c);

    await tester.tap(find.text('分析を中止'));
    await tester.pump();
    expect(c.state, isA<Cancelling>());
    expect(find.text('中止しています'), findsOneWidget);
    expect(
      tester
          .widget<OutlinedButton>(
            find.ancestor(
              of: find.text('分析を中止'),
              matching: find.byType(OutlinedButton),
            ),
          )
          .onPressed,
      isNull,
    );
    expect(
      tester
          .widget<FilledButton>(find.widgetWithText(FilledButton, '分析を開始'))
          .onPressed,
      isNull,
      reason: 'no new scan until the old scanner has exited',
    );

    exit.complete();
    await tester.pumpAndSettle();
    expect(c.state, isA<Cancelled>());
    expect(find.text('分析を中止しました。もう一度分析を開始できます。'), findsOneWidget);
    expect(find.text('分析結果'), findsNothing);

    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pumpAndSettle();
    expect(c.state, isA<Succeeded>());
    expect(find.text('分析結果'), findsOneWidget);
  });

  testWidgets('a scan that finishes after cancel is still not a result', (
    tester,
  ) async {
    final c = controller((_, control) async {
      await control.cancelled;
      return const ScanSucceeded('/out/codecensus-report.json');
    });
    await pumpAndStart(tester, c);
    await tester.tap(find.text('分析を中止'));
    await tester.pumpAndSettle();
    expect(c.state, isA<Cancelled>());
    expect(find.text('分析結果'), findsNothing);
  });

  testWidgets('closing the window mid-scan cancels and awaits the scanner', (
    tester,
  ) async {
    final exit = Completer<void>();
    final c = controller((_, control) async {
      await control.cancelled;
      await exit.future;
      return const ScanCancelled();
    });
    await pumpAndStart(tester, c);

    var answered = false;
    final response = tester.binding.handleRequestAppExit().then((r) {
      answered = true;
      return r;
    });
    await tester.pump();
    expect(c.state, isA<Cancelling>());
    expect(answered, isFalse, reason: 'the app waits for the scanner to exit');

    exit.complete();
    expect(await response, AppExitResponse.exit);
    expect(c.state, isA<Cancelled>());
  });

  test('cancelling while the report is being read ends Cancelled', () async {
    final read = Completer<ReportSummary>();
    final c = ScanController(
      runScan: (_, _) async => const ScanSucceeded('/out/report.json'),
      outputRoot: Directory('/out-root'),
      createRunDir: fakeRunDir,
      preflight: noPreflight,
      discardRun: noDiscard,
      readReport: (_) => read.future,
    );
    c.chooseFolder(Directory('/data'));
    final started = c.start();
    await pumpEventQueue();
    expect(c.state, isA<Scanning>());

    final cancelled = c.cancel();
    read.complete(summary);
    await cancelled;
    await started;

    expect(c.state, isA<Cancelled>());
  });

  testWidgets('closing the window with no scan running just exits', (
    tester,
  ) async {
    final c = controller(endless);
    await tester.pumpWidget(
      CodecensusApp(controller: c, pickFolder: () async => null),
    );
    expect(await tester.binding.handleRequestAppExit(), AppExitResponse.exit);
    expect(c.state, isA<Idle>());
  });
}
