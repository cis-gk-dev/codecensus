import 'dart:io';

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'support.dart';

const outPath = '/tmp/codecensus-out';

/// Runs the app to a finished scan whose report is [summary], with an opener
/// that records what the buttons ask the OS to open.
Future<List<Uri>> pumpSummary(
  WidgetTester tester,
  ReportSummary summary, {
  bool openSucceeds = true,
}) async {
  tester.view.physicalSize = const Size(1000, 4000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final opened = <Uri>[];
  final controller = ScanController(
    runScan: (_, _) async =>
        const ScanSucceeded('$outPath/codecensus-report.json'),
    outputRoot: Directory('/out-root'),
    createRunDir: (_) async => Directory(outPath),
    preflight: noPreflight,
    discardRun: noDiscard,
    readReport: (_) async => summary,
  );
  await tester.pumpWidget(
    CodecensusApp(
      controller: controller,
      pickFolder: () async => '/data/案件 A',
      openLocation: (uri) async {
        opened.add(uri);
        return openSucceeds;
      },
    ),
  );
  await tester.tap(find.text('分析するフォルダーを選択'));
  await tester.pump();
  await tester.ensureVisible(find.text('分析を開始'));
  await tester.pump();
  await tester.tap(find.text('分析を開始'));
  await tester.pumpAndSettle();
  expect(controller.state, isA<Succeeded>());
  return opened;
}

/// Every string the screen draws, including DataTable cells.
List<String> allText(WidgetTester tester) => [
  for (final w in tester.widgetList<Text>(find.byType(Text))) ?w.data,
];

void main() {
  testWidgets('shows the counts of a scan with generated and vendored files', (
    tester,
  ) async {
    final s = loadSummary('omissions');
    await pumpSummary(tester, s);

    expect(find.text('分析結果'), findsOneWidget);
    expect(find.text('ファイル総数: ${s.filesTotal}件'), findsOneWidget);
    expect(find.text('詳細に分析したファイル: ${s.parsed}件'), findsOneWidget);
    expect(find.text('行数などの集計のみのファイル: ${s.countedOnly}件'), findsOneWidget);

    // First-party languages and their total, in the table.
    for (final language in s.languages) {
      expect(find.text(language.language), findsOneWidget);
    }
    expect(find.text('合計'), findsOneWidget);
    expect(find.text('${s.inventoryTotals.files}'), findsWidgets);

    // Generated and vendored files are their own groups, never in the table.
    expect(find.text('自動生成されたファイル'), findsOneWidget);
    expect(find.text('外部ライブラリ（サードパーティ）'), findsOneWidget);
    String line(InventoryTotals c) =>
        'ファイル数: ${c.files} / コード: ${c.code}'
        ' / コメント: ${c.comments} / 空白: ${c.blanks}';
    expect(find.byKey(const ValueKey('bucket:generated')), findsOneWidget);
    expect(
      tester.widget<Text>(find.byKey(const ValueKey('bucket:generated'))).data,
      line(s.generated),
    );
    expect(
      tester.widget<Text>(find.byKey(const ValueKey('bucket:vendored'))).data,
      line(s.vendored),
    );
  });

  testWidgets('the headline counts programming lines, not data or prose', (
    tester,
  ) async {
    final json = loadReport('mixed-small');
    final inventory = json['inventory']! as Map<String, Object?>;
    inventory['kinds'] = {
      'programming': {'files': 2, 'code': 10, 'comments': 1, 'blanks': 0},
      'data': {'files': 1, 'code': 90, 'comments': 0, 'blanks': 0},
    };
    await pumpSummary(tester, ReportSummary.fromJson(json));

    expect(
      tester.widget<Text>(find.byKey(const ValueKey('linesOfCode'))).data,
      'コード行数: 10行',
    );
    expect(find.textContaining('プログラミング言語のコードだけを数えています'), findsOneWidget);
  });

  testWidgets('an older report headlines the totals and says so', (
    tester,
  ) async {
    final json = loadReport('mixed-small');
    (json['inventory']! as Map<String, Object?>).remove('kinds');
    final s = ReportSummary.fromJson(json);
    await pumpSummary(tester, s);

    expect(
      tester.widget<Text>(find.byKey(const ValueKey('linesOfCode'))).data,
      'コード行数: ${s.inventoryTotals.code}行',
    );
    expect(find.textContaining('種別ごとの内訳がない'), findsOneWidget);
  });

  testWidgets('explains unreadable folders and counts them in folders', (
    tester,
  ) async {
    final json = loadReport('omissions');
    (json['coverage'] as Map<String, Object?>)['unreadable_directories'] = 3;
    await pumpSummary(tester, ReportSummary.fromJson(json));

    expect(find.text('読み取れなかったフォルダー: 3個'), findsOneWidget);
    expect(find.textContaining('アクセス権限などの理由で開けなかった'), findsOneWidget);
  });

  testWidgets('groups skips and failures by reason with Japanese text', (
    tester,
  ) async {
    final s = loadSummary('omissions');
    await pumpSummary(tester, s);

    expect(find.text('読み取らなかったファイル'), findsOneWidget);
    expect(find.text('内容を読み取らなかったファイル'), findsOneWidget);
    expect(find.text('読み取りや分析に失敗したファイル'), findsOneWidget);
    expect(find.text('バイナリファイル: ${s.skipped['binary']}件'), findsOneWidget);
    expect(
      find.text('サイズが大きいファイル: ${s.skipped['oversized']}件'),
      findsOneWidget,
    );
    expect(find.text('シンボリックリンク: ${s.skipped['symlink']}件'), findsOneWidget);
    expect(find.text('読み取りに失敗: ${s.failed['io']}件'), findsOneWidget);
    expect(find.text('ファイルまたはフォルダーを読み取れませんでした。'), findsOneWidget);
    expect(find.text('すべてのファイルを読み取りました。'), findsNothing);
  });

  testWidgets('an unknown reason shows its key and a generic explanation', (
    tester,
  ) async {
    final report = loadReport('omissions');
    (report['coverage']! as Map<String, Object?>)['skipped'] = {'quantum': 2};
    (report['coverage']! as Map<String, Object?>)['failed'] = {'gremlin': 1};
    await pumpSummary(tester, ReportSummary.fromJson(report));

    expect(find.text('quantum: 2件'), findsOneWidget);
    expect(find.text('gremlin: 1件'), findsOneWidget);
    expect(
      find.text('この理由の説明は、このアプリには登録されていません。レポートの値をそのまま表示しています。'),
      findsNWidgets(2),
    );
    expect(tester.takeException(), isNull);
  });

  testWidgets('a full scan says nothing was left out', (tester) async {
    await pumpSummary(tester, loadSummary('mixed-small'));
    expect(find.text('すべてのファイルを読み取りました。'), findsOneWidget);
    expect(find.text('Java'), findsOneWidget);
    expect(find.text('JavaScript'), findsOneWidget);
    expect(find.text('PHP'), findsOneWidget);
  });

  for (final name in reportNames) {
    testWidgets('$name: no percentage and no score anywhere', (tester) async {
      await pumpSummary(tester, loadSummary(name));
      final text = allText(tester).join('\n');
      expect(text, isNot(contains('%')));
      expect(text, isNot(contains('％')));
      expect(text, isNot(contains('カバレッジ')));
      expect(text, isNot(contains('スコア')));
    });
  }

  testWidgets('opens the HTML report and the output folder', (tester) async {
    final opened = await pumpSummary(tester, loadSummary('mixed-small'));
    expect(find.text('HTMLレポートを開く'), findsOneWidget);
    expect(find.text('出力フォルダーを開く'), findsOneWidget);
    expect(find.textContaining(outPath), findsOneWidget);

    await tester.tap(find.text('HTMLレポートを開く'));
    await tester.pump();
    await tester.tap(find.text('出力フォルダーを開く'));
    await tester.pump();

    expect(opened, [
      Uri.file('$outPath/codecensus-report.html'),
      Uri.file(outPath),
    ]);
    expect(find.text('開けませんでした。出力フォルダーを手動で開いてください。'), findsNothing);
  });

  testWidgets('says so when the OS could not open it', (tester) async {
    await pumpSummary(tester, loadSummary('mixed-small'), openSucceeds: false);
    await tester.tap(find.text('出力フォルダーを開く'));
    await tester.pump();
    expect(find.text('開けませんでした。出力フォルダーを手動で開いてください。'), findsOneWidget);
  });

  testWidgets('states that nothing is sent and sharing is manual', (
    tester,
  ) async {
    await pumpSummary(tester, loadSummary('mixed-small'));
    expect(find.textContaining('どこにも送信しません'), findsOneWidget);
    expect(find.textContaining('ご自身の手で送って'), findsOneWidget);
  });
}
