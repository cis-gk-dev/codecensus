import 'dart:io';

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'details_support.dart';
import 'support.dart';

const advanced = '名前の扱いを変える（集計のみ／平文）';
final dialog = find.byKey(const ValueKey('plain-confirmation'));
final hashedNote = find.textContaining('結び付けて読めます');
final aggregateNote = find.textContaining('合計や分布などの集計値だけです');
final plainNote = find.textContaining('作成者（コミットした人）の名前とメールアドレスは、平文でも入りません');

late List<ScanRequest> requests;
var runFolders = 0;

ScanController newController() => ScanController(
  outputRoot: Directory('/out-root'),
  preflight: noPreflight,
  discardRun: noDiscard,
  createRunDir: (root) async {
    runFolders++;
    return fakeRunDir(root);
  },
  runScan: (request, _) async {
    requests.add(request);
    return const ScanSucceeded('/out/codecensus-report.json');
  },
  readReport: (_) async => ReportSummary.fromJson(
    detailsReportRaw('maven-springboot-${requests.last.privacy.cliValue}'),
  ),
);

Future<void> pumpApp(WidgetTester tester, ScanController controller) async {
  tester.view.physicalSize = const Size(1000, 2600);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    CodecensusApp(controller: controller, pickFolder: () async => '/data/in'),
  );
  await tester.tap(find.text('分析するフォルダーを選択'));
  await tester.pump();
}

Future<void> choose(WidgetTester tester, Privacy level) async {
  if (find.byKey(ValueKey('privacy-${level.cliValue}')).evaluate().isEmpty) {
    await tester.tap(find.text(advanced));
    await tester.pumpAndSettle();
  }
  await tester.tap(find.byKey(ValueKey('privacy-${level.cliValue}')));
  await tester.pump();
}

Privacy? selected(WidgetTester tester) => tester
    .widget<RadioGroup<Privacy>>(find.byType(RadioGroup<Privacy>))
    .groupValue;

Future<void> pressStart(WidgetTester tester) async {
  await tester.ensureVisible(find.text('分析を開始'));
  await tester.pump();
  await tester.tap(find.text('分析を開始'));
  await tester.pumpAndSettle();
}

void main() {
  setUp(() {
    requests = [];
    runFolders = 0;
  });

  group('the choice', () {
    testWidgets('is under collapsed advanced settings, with hashed selected', (
      tester,
    ) async {
      await pumpApp(tester, newController());
      expect(find.text(advanced), findsOneWidget);
      for (final level in Privacy.values) {
        expect(find.byKey(ValueKey('privacy-${level.cliValue}')), findsNothing);
      }
      expect(find.text('図1　名前はハッシュに置き換わります（架空のファイルの例）'), findsOneWidget);

      await tester.tap(find.text(advanced));
      await tester.pumpAndSettle();
      for (final level in Privacy.values) {
        expect(
          find.byKey(ValueKey('privacy-${level.cliValue}')),
          findsOneWidget,
        );
      }
      expect(selected(tester), Privacy.hashed);
      expect(find.textContaining('保存されません'), findsOneWidget);
    });

    testWidgets('changes the explanation, whose figure and legend stay in '
        'view when the settings are collapsed', (tester) async {
      await pumpApp(tester, newController());
      // Collapsed: the figure and its legend; the notes open with the choice.
      expect(find.textContaining('置き換え　'), findsOneWidget);
      expect(hashedNote, findsNothing);

      await tester.ensureVisible(find.text(advanced));
      await tester.pump();
      await tester.tap(find.text(advanced));
      await tester.pumpAndSettle();
      expect(hashedNote, findsOneWidget);
      expect(aggregateNote, findsNothing);
      expect(plainNote, findsNothing);
      expect(find.textContaining('「ハッシュ化」されます'), findsOneWidget);
      expect(find.textContaining('1.4.0-SNAPSHOT'), findsOneWidget);

      await choose(tester, Privacy.aggregate);
      expect(find.text('図1　名前の一覧は入りません（架空のファイルの例）'), findsOneWidget);
      expect(aggregateNote, findsOneWidget);
      expect(hashedNote, findsNothing);
      expect(find.textContaining('「ハッシュ化」されます'), findsNothing);
      expect(find.textContaining('1.4.0-SNAPSHOT'), findsNothing);
      expect(find.textContaining('社内ライブラリは、件数だけが入ります'), findsOneWidget);

      await choose(tester, Privacy.plain);
      expect(find.text('図1　名前はそのまま入ります（架空のファイルの例）'), findsOneWidget);
      expect(plainNote, findsOneWidget);
      expect(aggregateNote, findsNothing);
      expect(find.textContaining('相対パス'), findsOneWidget);

      await tester.tap(find.text(advanced));
      await tester.pumpAndSettle();
      expect(find.text('図1　名前はそのまま入ります（架空のファイルの例）'), findsOneWidget);
      expect(find.textContaining('入らない　作成者の名前とメールアドレス'), findsOneWidget);
      expect(plainNote, findsNothing);
    });

    testWidgets('cannot be changed while a scan runs', (tester) async {
      final c = ScanController(
        outputRoot: Directory('/out-root'),
        preflight: noPreflight,
        discardRun: noDiscard,
        createRunDir: fakeRunDir,
        runScan: (_, control) async {
          await control.cancelled;
          return const ScanCancelled();
        },
      );
      await pumpApp(tester, c);
      await choose(tester, Privacy.aggregate);
      await tester.ensureVisible(find.text('分析を開始'));
      await tester.pump();
      await tester.tap(find.text('分析を開始'));
      await tester.pump();
      expect(c.state, isA<Scanning>());
      await tester.tap(find.byKey(const ValueKey('privacy-plain')));
      await tester.pump();
      expect(c.privacy, Privacy.hashed);
      expect(dialog, findsNothing);
      await c.cancel();
      await tester.pumpAndSettle();
    });
  });

  group('a plain scan', () {
    testWidgets('asks first, saying what the report will hold', (tester) async {
      await pumpApp(tester, newController());
      await choose(tester, Privacy.plain);
      await tester.ensureVisible(find.text('分析を開始'));
      await tester.pump();
      await tester.tap(find.text('分析を開始'));
      await tester.pumpAndSettle();
      expect(dialog, findsOneWidget);
      expect(find.text('平文で分析しますか？'), findsOneWidget);
      expect(find.textContaining('実際のファイルパス'), findsOneWidget);
      expect(
        find.descendant(
          of: dialog,
          matching: find.textContaining('作成者の名前とメールアドレス'),
        ),
        findsOneWidget,
      );
      expect(requests, isEmpty);
      expect(runFolders, 0);
    });

    testWidgets('cancelling starts no scan, creates no folder and leaves '
        'hashed', (tester) async {
      final c = newController();
      await pumpApp(tester, c);
      await choose(tester, Privacy.plain);
      await pressStart(tester);
      await tester.tap(find.text('キャンセル'));
      await tester.pumpAndSettle();
      expect(dialog, findsNothing);
      expect(requests, isEmpty);
      expect(runFolders, 0);
      expect(c.state, isA<FolderChosen>());
      expect(c.privacy, Privacy.hashed);
      expect(selected(tester), Privacy.hashed);
      expect(find.text('図1　名前はハッシュに置き換わります（架空のファイルの例）'), findsOneWidget);
    });

    testWidgets('Escape cancels it too', (tester) async {
      final c = newController();
      await pumpApp(tester, c);
      await choose(tester, Privacy.plain);
      await pressStart(tester);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(dialog, findsNothing);
      expect(requests, isEmpty);
      expect(c.privacy, Privacy.hashed);
    });

    testWidgets('Enter alone does not confirm: cancel has the focus', (
      tester,
    ) async {
      await pumpApp(tester, newController());
      await choose(tester, Privacy.plain);
      await pressStart(tester);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(requests, isEmpty);
    });

    testWidgets('confirming scans with --confirm-plain, and the review '
        'screen shows plain', (tester) async {
      final c = newController();
      await pumpApp(tester, c);
      await choose(tester, Privacy.plain);
      await pressStart(tester);
      await tester.tap(find.text('平文で分析する'));
      await tester.pumpAndSettle();

      expect(requests, hasLength(1));
      expect(requests.single.privacy, Privacy.plain);
      expect(
        ScannerProcess.arguments(requests.single),
        contains('--confirm-plain'),
      );
      expect(c.state, isA<Succeeded>());
      final banner = find.byKey(const ValueKey('result-privacy-banner'));
      expect(banner, findsOneWidget);
      expect(
        find.descendant(of: banner, matching: find.text('プライバシー設定: plain')),
        findsOneWidget,
      );
      expect(
        find.descendant(of: banner, matching: find.textContaining('平文（plain）')),
        findsOneWidget,
      );
    });

    testWidgets('a second plain scan asks again, and the level between '
        'is hashed', (tester) async {
      final c = newController();
      await pumpApp(tester, c);
      await choose(tester, Privacy.plain);
      await pressStart(tester);
      await tester.tap(find.text('平文で分析する'));
      await tester.pumpAndSettle();
      expect(selected(tester), Privacy.hashed);
      expect(find.text('図1　名前はハッシュに置き換わります（架空のファイルの例）'), findsOneWidget);

      await choose(tester, Privacy.plain);
      await pressStart(tester);
      expect(dialog, findsOneWidget, reason: 'asked again');
      expect(requests, hasLength(1), reason: 'nothing started yet');
      await tester.tap(find.text('平文で分析する'));
      await tester.pumpAndSettle();
      expect(requests, hasLength(2));
      expect(
        ScannerProcess.arguments(requests.last),
        contains('--confirm-plain'),
      );
    });

    testWidgets('the next scan after a plain one is hashed and has no '
        'confirmation', (tester) async {
      final c = newController();
      await pumpApp(tester, c);
      await choose(tester, Privacy.plain);
      await pressStart(tester);
      await tester.tap(find.text('平文で分析する'));
      await tester.pumpAndSettle();

      await pressStart(tester);
      expect(dialog, findsNothing);
      expect(requests, hasLength(2));
      expect(requests.last.privacy, Privacy.hashed);
      expect(
        ScannerProcess.arguments(requests.last),
        isNot(contains('--confirm-plain')),
      );
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('result-privacy-banner')),
          matching: find.text('プライバシー設定: hashed'),
        ),
        findsOneWidget,
      );
    });

    testWidgets('after an app restart the level is hashed and nothing '
        'asks', (tester) async {
      final first = newController();
      await pumpApp(tester, first);
      await choose(tester, Privacy.plain);
      await pressStart(tester);
      await tester.tap(find.text('平文で分析する'));
      await tester.pumpAndSettle();
      await choose(tester, Privacy.plain);

      // A new process: a new controller, and no storage to read from.
      await tester.pumpWidget(const SizedBox.shrink());
      final second = newController();
      await pumpApp(tester, second);
      expect(second.privacy, Privacy.hashed);
      expect(find.text('図1　名前はハッシュに置き換わります（架空のファイルの例）'), findsOneWidget);
      await tester.tap(find.text(advanced));
      await tester.pumpAndSettle();
      expect(selected(tester), Privacy.hashed);
      await pressStart(tester);
      expect(dialog, findsNothing);
      expect(requests.last.privacy, Privacy.hashed);
    });
  });

  group('the review screen', () {
    for (final level in [Privacy.aggregate, Privacy.hashed]) {
      testWidgets('names the ${level.cliValue} level', (tester) async {
        await pumpApp(tester, newController());
        await choose(tester, level);
        await pressStart(tester);
        expect(dialog, findsNothing);
        expect(requests.single.privacy, level);
        expect(
          find.descendant(
            of: find.byKey(const ValueKey('result-privacy-banner')),
            matching: find.text('プライバシー設定: ${level.cliValue}'),
          ),
          findsOneWidget,
        );
      });
    }
  });
}
