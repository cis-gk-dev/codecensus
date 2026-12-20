// One widget test per failure message, the partial-coverage notice, the
// collapsed details and the rule that a failure shows nothing from an earlier
// scan.
import 'dart:io';

import 'package:codecensus_desktop/l10n/app_localizations_ja.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_failure.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'support.dart';

const reportPath = '/out/codecensus-report.json';
final l10n = AppLocalizationsJa();

/// Scans that end as [outcomes] say, one per run, then repeat the last.
ScanController controllerFor(
  List<ScanOutcome> outcomes, {
  ReportReader? readReport,
}) {
  var run = 0;
  return ScanController(
    runScan: (_, _) async {
      final index = run < outcomes.length ? run : outcomes.length - 1;
      run++;
      return outcomes[index];
    },
    outputRoot: Directory('/'),
    createRunDir: fakeRunDir,
    preflight: noPreflight,
    discardRun: noDiscard,
    readReport: readReport ?? (_) async => loadSummary('mixed-small'),
  );
}

Future<void> startScan(WidgetTester tester, ScanController c) async {
  await tester.pumpWidget(
    CodecensusApp(controller: c, pickFolder: () async => '/data/案件'),
  );
  await tester.tap(find.text(l10n.chooseFolder));
  await tester.pump();
  await tester.tap(find.text(l10n.startScan));
  await tester.pumpAndSettle();
}

/// Opens the details dialog of the finished-scan screen.
Future<void> openDetails(WidgetTester tester) async {
  await tester.tap(find.byKey(const ValueKey('show-details')));
  await tester.pumpAndSettle();
}

/// The Japanese message and next step each failure shows, and its buttons.
const screens = <String, (String, String, List<String>)>{
  'scannerMissing': ('分析用のスキャナーを起動できませんでした。', 'アプリを再インストールしてください。', []),
  'scanFailed': (
    '分析に失敗しました。レポートは作成されていません。',
    '分析するフォルダーと出力先にアクセスできるか確認して、もう一度お試しください。',
    ['もう一度分析する'],
  ),
  'usageRejected': (
    'スキャナーが分析の設定を受け付けませんでした。',
    '設定を初期状態に戻して、もう一度お試しください。',
    ['設定を初期状態に戻す'],
  ),
  'unexpectedExit': (
    'スキャナーが途中で予期せず終了しました。レポートは作成されていません。',
    'もう一度お試しください。繰り返し起きる場合は、アプリを再起動してください。',
    ['もう一度分析する'],
  ),
  'reportMissing': (
    '分析は終了しましたが、レポートのファイルが見つかりません。',
    'もう一度分析してください。',
    ['もう一度分析する'],
  ),
  'reportUnreadable': (
    'レポートを読み取れませんでした。',
    'ファイルが壊れている可能性があります。もう一度分析してください。',
    ['もう一度分析する'],
  ),
  'reportIncompatible': (
    'レポートの形式が、このアプリに対応していません。',
    'アプリとスキャナーのバージョンが一致していない可能性があります。アプリを再インストールしてください。',
    [],
  ),
  'privacyMismatch': (
    'レポートのプライバシー設定が、指定した設定と一致しません。安全のため、結果は表示しません。',
    'もう一度分析してください。解決しない場合は、アプリを再インストールしてください。',
    ['もう一度分析する'],
  ),
};

void main() {
  test('the screens table covers every failure kind', () {
    expect(screens.keys.toSet(), {
      for (final kind in ScanFailureKind.values) kind.name,
    });
  });

  /// The outcome (and reader) that makes the controller end in [kind].
  ({List<ScanOutcome> outcomes, ReportReader? reader}) endingIn(
    ScanFailureKind kind,
  ) {
    const ok = ScanSucceeded(reportPath);
    Future<ReportSummary> throws(Object e) async => throw e;
    return switch (kind) {
      ScanFailureKind.scannerMissing => (
        outcomes: [const ScanFailed(null)],
        reader: null,
      ),
      ScanFailureKind.scanFailed => (
        outcomes: [const ScanFailed(1)],
        reader: null,
      ),
      ScanFailureKind.usageRejected => (
        outcomes: [const ScanFailed(2)],
        reader: null,
      ),
      ScanFailureKind.unexpectedExit => (
        outcomes: [const ScanFailed(-9)],
        reader: null,
      ),
      ScanFailureKind.reportMissing => (
        outcomes: [ok],
        reader: (_) =>
            throws(const ReportProblem(ScanFailureKind.reportMissing)),
      ),
      ScanFailureKind.reportUnreadable => (
        outcomes: [ok],
        reader: (_) => throws(const FormatException('bad')),
      ),
      ScanFailureKind.reportIncompatible => (
        outcomes: [ok],
        reader: (_) =>
            throws(const ReportProblem(ScanFailureKind.reportIncompatible)),
      ),
      ScanFailureKind.privacyMismatch => (
        outcomes: [ok],
        reader: (_) async => ReportSummary.fromJson(
          loadReport('mixed-small')
            ..['meta'] = {
              ...(loadReport('mixed-small')['meta']! as Map<String, Object?>),
              'privacy': 'plain',
            },
        ),
      ),
    };
  }

  for (final MapEntry(key: name, value: (message, next, buttons))
      in screens.entries) {
    testWidgets('$name: message, next step and buttons', (tester) async {
      final kind = ScanFailureKind.values.byName(name);
      final ending = endingIn(kind);
      final c = controllerFor(ending.outcomes, readReport: ending.reader);
      await startScan(tester, c);

      expect((c.state as Failed).failure.kind, kind);
      expect(find.text(message), findsOneWidget);
      expect(find.text(next), findsOneWidget);
      for (final label in ['もう一度分析する', '設定を初期状態に戻す']) {
        expect(
          find.widgetWithText(FilledButton, label),
          buttons.contains(label) ? findsOneWidget : findsNothing,
          reason: label,
        );
      }
      expect(find.byKey(const ValueKey('done-view')), findsNothing);
    });
  }

  testWidgets('a usage error: the reset button returns to the folder', (
    tester,
  ) async {
    final c = controllerFor([const ScanFailed(2)]);
    await startScan(tester, c);
    await tester.tap(find.text('設定を初期状態に戻す'));
    await tester.pump();
    expect(c.state, isA<FolderChosen>());
    expect(find.byKey(const ValueKey('failure-view')), findsNothing);
    expect(find.text('スキャナーが分析の設定を受け付けませんでした。'), findsNothing);
  });

  testWidgets('retry runs the scan again', (tester) async {
    final c = controllerFor([
      const ScanFailed(1),
      const ScanSucceeded(reportPath),
    ]);
    await startScan(tester, c);
    await tester.tap(find.text('もう一度分析する'));
    await tester.pumpAndSettle();
    expect(c.state, isA<Succeeded>());
    expect(find.byKey(const ValueKey('done-view')), findsOneWidget);
    expect(find.text('分析に失敗しました。レポートは作成されていません。'), findsNothing);
  });

  group('stderr details', () {
    const stderr = [
      'scanning 1 root(s)',
      'error: scan path does not exist: /x',
    ];

    testWidgets('are collapsed by default and shown on request', (
      tester,
    ) async {
      final c = controllerFor([const ScanFailed(1, stderr)]);
      await startScan(tester, c);

      expect(find.byKey(const ValueKey('failure-details')), findsOneWidget);
      expect(find.textContaining('scan path does not exist'), findsNothing);
      expect(find.textContaining('終了コード'), findsNothing);

      await tester.tap(find.byKey(const ValueKey('failure-details')));
      await tester.pumpAndSettle();
      expect(
        find.text(
          '終了コード: 1\nscanning 1 root(s)\nerror: scan path does not exist: /x',
        ),
        findsOneWidget,
      );
    });

    testWidgets('are hidden when the scanner never started', (tester) async {
      final c = controllerFor([const ScanFailed(null)]);
      await startScan(tester, c);
      expect(find.byKey(const ValueKey('failure-details')), findsNothing);
    });

    testWidgets('of a bad report stay behind the same control', (tester) async {
      final c = controllerFor([
        const ScanSucceeded(reportPath, stderrTail: stderr),
      ], readReport: (_) async => throw const FormatException('x'));
      await startScan(tester, c);
      expect(find.byKey(const ValueKey('failure-details')), findsOneWidget);
      expect(find.textContaining('scan path does not exist'), findsNothing);
    });
  });

  group('partial coverage (exit 3)', () {
    ReportSummary withCoverage(Map<String, Object?> changes) {
      final report = loadReport('omissions');
      final coverage = {
        ...(report['coverage']! as Map<String, Object?>),
        ...changes,
      };
      return ReportSummary.fromJson({...report, 'coverage': coverage});
    }

    testWidgets('shows the notice, its reasons, a retry and the summary', (
      tester,
    ) async {
      final c = controllerFor(
        [const ScanSucceeded(reportPath, partial: true)],
        readReport: (_) async => withCoverage({
          'unreadable_directories': 2,
          'incomplete_first_party': 5,
          'failed': {'io': 1},
        }),
      );
      await startScan(tester, c);
      expect(find.byKey(const ValueKey('partial-short')), findsOneWidget);
      await openDetails(tester);
      expect(find.text('一部のファイルを分析できませんでした'), findsOneWidget);
      expect(
        find.text('アクセス権限などの理由で開けなかったフォルダーが2個あります。中のファイルは数えていません。'),
        findsOneWidget,
      );
      expect(find.text('読み取りに失敗した、またはサイズの上限を超えたファイルが5件あります。'), findsOneWidget);
      expect(find.widgetWithText(FilledButton, 'もう一度分析する'), findsOneWidget);
      expect(find.text(l10n.viewSummary), findsOneWidget);
    });

    testWidgets('oversized files only: reason shown, no recovery offered', (
      tester,
    ) async {
      final c = controllerFor(
        [const ScanSucceeded(reportPath, partial: true)],
        readReport: (_) async => withCoverage({
          'unreadable_directories': 0,
          'incomplete_first_party': 3,
          'failed': <String, Object?>{},
          'skipped': {'oversized': 3},
        }),
      );
      await startScan(tester, c);
      expect(find.byKey(const ValueKey('partial-short')), findsOneWidget);
      await openDetails(tester);
      expect(find.text('一部のファイルを分析できませんでした'), findsOneWidget);
      expect(find.widgetWithText(FilledButton, 'もう一度分析する'), findsNothing);
      expect(find.text(l10n.viewSummary), findsOneWidget);
    });

    testWidgets('exit 3 whose report names no reason says where to look', (
      tester,
    ) async {
      final c = controllerFor(
        [const ScanSucceeded(reportPath, partial: true)],
        readReport: (_) async => withCoverage({
          'unreadable_directories': 0,
          'incomplete_first_party': 0,
        }),
      );
      await startScan(tester, c);
      await openDetails(tester);
      expect(find.text('理由は、下の「読み取らなかったファイル」で確認できます。'), findsOneWidget);
    });

    testWidgets('a complete scan shows no partial notice', (tester) async {
      final c = controllerFor([const ScanSucceeded(reportPath)]);
      await startScan(tester, c);
      expect(find.byKey(const ValueKey('partial-short')), findsNothing);
      await openDetails(tester);
      expect(find.text('一部のファイルを分析できませんでした'), findsNothing);
      expect(find.text(l10n.viewSummary), findsOneWidget);
    });

    testWidgets('a complete scan with skipped files explains the exclusions', (
      tester,
    ) async {
      final c = controllerFor(
        [const ScanSucceeded(reportPath)],
        readReport: (_) async => withCoverage({
          'unreadable_directories': 0,
          'incomplete_first_party': 0,
          'skipped': {'binary': 2},
        }),
      );
      await startScan(tester, c);
      await openDetails(tester);
      expect(
        find.text('バイナリや圧縮されたコードなど、読み取らない種類のファイルは、数だけを記録します。これは正常な動作です。'),
        findsOneWidget,
      );
    });
  });

  testWidgets('after a failure no data from the earlier scan is shown', (
    tester,
  ) async {
    final c = controllerFor([
      const ScanSucceeded(reportPath),
      const ScanFailed(1),
    ]);
    await startScan(tester, c);
    expect(find.byKey(const ValueKey('done-view')), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('new-scan')));
    await tester.pumpAndSettle();
    await tester.tap(find.text(l10n.startScan));
    await tester.pumpAndSettle();
    expect(c.state, isA<Failed>());
    expect(find.byKey(const ValueKey('done-view')), findsNothing);
    expect(find.byKey(const ValueKey('language-bars')), findsNothing);
    expect(find.textContaining(l10n.outputFolder), findsNothing);
  });
}
