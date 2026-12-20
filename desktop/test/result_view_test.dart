import 'dart:io';

import 'package:codecensus_desktop/l10n/app_localizations_ja.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

import 'details_support.dart';
import 'support.dart';

final l10n = AppLocalizationsJa();

/// Runs the app to a finished scan of the real report [name].
Future<Directory> pumpFinishedScan(WidgetTester tester, String name) async {
  tester.view.physicalSize = const Size(1100, 6000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final outDir = outDirWith(detailsReportBytes(name));
  final controller = ScanController(
    runScan: (_, _) async =>
        ScanSucceeded(p.join(outDir.path, reportJsonFileName)),
    outputRoot: Directory('/'),
    createRunDir: (_) async => outDir,
    preflight: noPreflight,
    readReport: (path) async => ReportSummary.fromJson(detailsReportRaw(name)),
  );
  await tester.pumpWidget(
    CodecensusApp(
      controller: controller,
      pickFolder: () async => '/data/案件 A',
      openLocation: (_) async => true,
    ),
  );
  await tester.tap(find.text(l10n.chooseFolder));
  await tester.pump();
  await tester.tap(find.text(l10n.startScan));
  await tester.pumpAndSettle();
  expect(controller.state, isA<Succeeded>());
  await tester.tap(find.byKey(const ValueKey('show-details')));
  await tester.pumpAndSettle();
  expect(find.byKey(const ValueKey('details-dialog')), findsOneWidget);
  return outDir;
}

void main() {
  // The dialog's title is also 詳細, so look only inside the toggle.
  final toggle = find.byWidgetPredicate((w) => w is SegmentedButton);
  final summaryToggle = find.descendant(
    of: toggle,
    matching: find.text(l10n.viewSummary),
  );
  final detailsToggle = find.descendant(
    of: toggle,
    matching: find.text(l10n.viewDetails),
  );

  testWidgets('the 詳細 toggle opens the details and サマリー returns', (
    tester,
  ) async {
    await pumpFinishedScan(tester, 'maven-springboot-hashed');
    expect(find.text('分析結果'), findsOneWidget);
    expect(find.text('スキャンの情報'), findsNothing);
    expect(find.byKey(const ValueKey('details-loading')), findsNothing);

    await tester.tap(detailsToggle);
    await tester.pump();
    expect(find.byKey(const ValueKey('details-loading')), findsOneWidget);
    await pumpUntil(tester, find.text('スキャンの情報'));
    expect(find.text('分析結果').hitTestable(), findsNothing);
    expect(find.textContaining('プライバシー設定: hashed'), findsWidgets);

    await tester.tap(summaryToggle);
    await tester.pump();
    expect(find.text('分析結果').hitTestable(), findsOneWidget);
    expect(find.text('スキャンの情報').hitTestable(), findsNothing);

    // The second visit does not read the report again.
    await tester.tap(detailsToggle);
    await tester.pump();
    expect(find.byKey(const ValueKey('details-loading')), findsNothing);
    expect(find.text('スキャンの情報').hitTestable(), findsOneWidget);
  });

  testWidgets('the summary stays what it was, plus the toggle', (tester) async {
    await pumpFinishedScan(tester, 'touchpoints-java-hashed');
    expect(summaryToggle, findsOneWidget);
    expect(detailsToggle, findsOneWidget);
    expect(find.text(l10n.openReport), findsWidgets);
  });
}
