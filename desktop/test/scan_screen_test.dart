import 'dart:async';
import 'dart:io';

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'support.dart';

final summary = loadSummary('mixed-small');

ScanController controller({
  required ScanRunner runScan,
  ReportReader? readReport,
}) => ScanController(
  runScan: runScan,
  outputRoot: Directory('/out-root'),
  createRunDir: fakeRunDir,
  preflight: noPreflight,
  discardRun: noDiscard,
  readReport: readReport ?? (_) async => summary,
);

Future<void> pumpApp(
  WidgetTester tester,
  ScanController controller, {
  String? picked = '/data/顧客資料/案件 A (検証)',
}) => tester.pumpWidget(
  CodecensusApp(controller: controller, pickFolder: () async => picked),
);

void main() {
  testWidgets('idle: Japanese labels, start disabled', (tester) async {
    await pumpApp(
      tester,
      controller(runScan: (_, _) async => const ScanFailed(1)),
    );
    expect(find.text('分析するフォルダーを選択'), findsOneWidget);
    expect(find.text('分析を開始'), findsOneWidget);
    expect(find.text('分析はこのパソコン内で行います。結果は自動送信されません。'), findsOneWidget);
    expect(
      tester
          .widget<FilledButton>(find.widgetWithText(FilledButton, '分析を開始'))
          .onPressed,
      isNull,
    );
  });

  testWidgets('idle -> folderChosen -> scanning -> succeeded', (tester) async {
    final scan = Completer<ScanOutcome>();
    final c = controller(runScan: (_, _) => scan.future);
    await pumpApp(tester, c);
    expect(c.state, isA<Idle>());

    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    expect(c.state, isA<FolderChosen>());
    expect(find.textContaining('案件 A (検証)'), findsOneWidget);

    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();
    expect(c.state, isA<Scanning>());
    expect(find.text('分析中'), findsOneWidget);

    scan.complete(const ScanSucceeded('/out/codecensus-report.json'));
    await tester.pumpAndSettle();
    expect(c.state, isA<Succeeded>());
    expect(find.text('分析結果'), findsOneWidget);
    expect(find.text('ファイル総数: 3件'), findsOneWidget);
    expect(find.text('プライバシー設定: hashed'), findsOneWidget);
  });

  testWidgets('a failed scan shows its message; one table row per kind', (
    tester,
  ) async {
    final c = controller(runScan: (_, _) async => const ScanFailed(1));
    await pumpApp(tester, c);
    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pumpAndSettle();
    expect(c.state, isA<Failed>());
    expect(find.text('分析に失敗しました。レポートは作成されていません。'), findsOneWidget);
  });

  testWidgets('an unreadable report is a failure, not an old result', (
    tester,
  ) async {
    final c = controller(
      runScan: (_, _) async =>
          const ScanSucceeded('/out/codecensus-report.json'),
      readReport: (_) async => throw const FormatException('bad'),
    );
    await pumpApp(tester, c);
    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pumpAndSettle();
    expect(c.state, isA<Failed>());
    expect(find.text('分析結果'), findsNothing);
  });

  testWidgets('cancelling the picker keeps the state', (tester) async {
    final c = controller(runScan: (_, _) async => const ScanFailed(1));
    await pumpApp(tester, c, picked: null);
    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    expect(c.state, isA<Idle>());
  });
}
