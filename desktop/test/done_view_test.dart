// The finished-scan screen and the screens that lead back from it: the three
// numbers, the language bars, new scan, the details dialog, the failure
// screen's way back and the report and folder buttons.
import 'dart:io';

import 'package:codecensus_desktop/l10n/app_localizations_ja.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:intl/intl.dart';

import 'support.dart';

const outPath = '/tmp/codecensus-out';
const folder = '/data/案件 A';
final l10n = AppLocalizationsJa();
final number = NumberFormat.decimalPattern('ja');

final doneView = find.byKey(const ValueKey('done-view'));
final bars = find.byKey(const ValueKey('language-bars'));
final detailsDialog = find.byKey(const ValueKey('details-dialog'));

/// Runs the app until the scan ends as [outcome] says. [opened] collects what
/// the buttons ask the OS to open.
Future<ScanController> pumpScan(
  WidgetTester tester, {
  ScanOutcome outcome = const ScanSucceeded('$outPath/codecensus-report.json'),
  ReportSummary? summary,
  List<Uri>? opened,
  bool openSucceeds = true,
}) async {
  final c = ScanController(
    runScan: (_, _) async => outcome,
    outputRoot: Directory('/out-root'),
    createRunDir: (_) async => Directory(outPath),
    preflight: noPreflight,
    discardRun: noDiscard,
    readReport: (_) async => summary ?? loadSummary('mixed-small'),
  );
  await tester.pumpWidget(
    CodecensusApp(
      controller: c,
      pickFolder: () async => folder,
      openLocation: (uri) async {
        opened?.add(uri);
        return openSucceeds;
      },
    ),
  );
  await tester.tap(find.text(l10n.chooseFolder));
  await tester.pump();
  await tester.tap(find.text(l10n.startScan));
  await tester.pumpAndSettle();
  return c;
}

/// The mixed-small report with [extra] more languages than it has.
ReportSummary withLanguages(int extra) {
  final report = loadReport('mixed-small');
  final inventory = report['inventory']! as Map<String, Object?>;
  final languages = {
    ...(inventory['languages']! as Map<String, Object?>),
    for (var i = 0; i < extra; i++)
      'Lang$i': {'blanks': 1, 'code': 1 + i, 'comments': 0, 'files': 1},
  };
  return ReportSummary.fromJson({
    ...report,
    'inventory': {...inventory, 'languages': languages},
  });
}

void main() {
  group('the finished scan', () {
    testWidgets('shows the three numbers of the report', (tester) async {
      final s = loadSummary('mixed-small');
      await pumpScan(tester, summary: s);
      expect(find.text(l10n.doneTitle), findsOneWidget);
      for (final (value, label) in [
        (number.format(s.filesTotal), l10n.statFiles),
        (number.format(s.inventoryTotals.code), l10n.statLines),
        ('${s.languages.length}', l10n.statLanguages),
      ]) {
        final stat = find.descendant(of: doneView, matching: find.text(value));
        expect(stat, findsWidgets, reason: label);
        expect(find.text(label), findsOneWidget);
      }
      expect(find.byKey(const ValueKey('partial-short')), findsNothing);
    });

    testWidgets('draws one bar per language with its lines of code', (
      tester,
    ) async {
      final s = loadSummary('mixed-small');
      await pumpScan(tester, summary: s);
      expect(
        find.descendant(
          of: bars,
          matching: find.byType(LinearProgressIndicator),
        ),
        findsNWidgets(s.languages.length),
      );
      for (final row in s.languages) {
        expect(
          find.descendant(of: bars, matching: find.text(row.language)),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: bars,
            matching: find.text(l10n.linesShort(row.counts.code)),
          ),
          findsOneWidget,
        );
      }
      expect(find.text(l10n.moreLanguages(1)), findsNothing);
    });

    testWidgets('shows the four languages with most code and counts the rest', (
      tester,
    ) async {
      final s = withLanguages(3);
      await pumpScan(tester, summary: s);
      final top =
          ([...s.languages]
                ..sort((a, b) => b.counts.code.compareTo(a.counts.code)))
              .take(4)
              .toList();
      final bar = find.descendant(of: bars, matching: find.byType(Text));
      expect(
        find.descendant(
          of: bars,
          matching: find.byType(LinearProgressIndicator),
        ),
        findsNWidgets(4),
      );
      expect([
        for (final w in tester.widgetList<Text>(bar)) w.data,
      ], containsAll([for (final row in top) row.language]));
      expect(
        find.text(l10n.moreLanguages(s.languages.length - 4)),
        findsOneWidget,
      );
    });

    testWidgets('names the output folder', (tester) async {
      await pumpScan(tester);
      expect(find.text('${l10n.outputFolder}: $outPath'), findsOneWidget);
    });
  });

  group('new scan', () {
    testWidgets('returns to the setup with the same folder selected', (
      tester,
    ) async {
      final c = await pumpScan(tester);
      await tester.tap(find.byKey(const ValueKey('new-scan')));
      await tester.pumpAndSettle();
      expect(c.state, isA<FolderChosen>());
      expect(doneView, findsNothing);
      expect(
        tester.widget<Text>(find.byKey(const ValueKey('selected-folder'))).data,
        folder,
      );
      expect(
        tester
            .widget<FilledButton>(
              find.widgetWithText(FilledButton, l10n.startScan),
            )
            .onPressed,
        isNotNull,
      );
    });
  });

  group('the details dialog', () {
    testWidgets('holds the summary and details tabs', (tester) async {
      await pumpScan(tester);
      expect(detailsDialog, findsNothing);
      await tester.tap(find.byKey(const ValueKey('show-details')));
      await tester.pumpAndSettle();
      expect(detailsDialog, findsOneWidget);
      final toggle = find.descendant(
        of: detailsDialog,
        matching: find.byWidgetPredicate((w) => w is SegmentedButton),
      );
      expect(
        find.descendant(of: toggle, matching: find.text(l10n.viewSummary)),
        findsOneWidget,
      );
      expect(
        find.descendant(of: toggle, matching: find.text(l10n.viewDetails)),
        findsOneWidget,
      );
      expect(find.text(l10n.partialTitle), findsNothing);

      await tester.tap(find.byKey(const ValueKey('close-details')));
      await tester.pumpAndSettle();
      expect(detailsDialog, findsNothing);
      expect(doneView, findsOneWidget);
    });

    testWidgets('a partial scan says so on the screen and in the dialog', (
      tester,
    ) async {
      await pumpScan(
        tester,
        outcome: const ScanSucceeded(
          '$outPath/codecensus-report.json',
          partial: true,
        ),
      );
      expect(find.text(l10n.partialShort), findsOneWidget);
      await tester.tap(find.byKey(const ValueKey('show-details')));
      await tester.pumpAndSettle();
      expect(
        find.descendant(
          of: detailsDialog,
          matching: find.text(l10n.partialTitle),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: detailsDialog,
          matching: find.text(l10n.viewSummary),
        ),
        findsOneWidget,
      );
    });
  });

  group('the failure screen', () {
    testWidgets('back returns to the setup with the same folder', (
      tester,
    ) async {
      final c = await pumpScan(tester, outcome: const ScanFailed(1));
      expect(c.state, isA<Failed>());
      await tester.tap(find.byKey(const ValueKey('failure-back')));
      await tester.pumpAndSettle();
      expect(c.state, isA<FolderChosen>());
      expect(find.byKey(const ValueKey('failure-view')), findsNothing);
      expect(
        tester.widget<Text>(find.byKey(const ValueKey('selected-folder'))).data,
        folder,
      );
    });
  });

  group('the report and folder buttons', () {
    testWidgets('open the report file and the output folder', (tester) async {
      final opened = <Uri>[];
      await pumpScan(tester, opened: opened);
      await tester.tap(find.byKey(const ValueKey('open-report')));
      await tester.pump();
      await tester.tap(find.byKey(const ValueKey('open-folder')));
      await tester.pump();
      expect(opened, [
        Uri.file('$outPath/codecensus-report.html'),
        Uri.file(outPath),
      ]);
      expect(find.text(l10n.openFailed), findsNothing);
    });

    for (final key in ['open-report', 'open-folder']) {
      testWidgets('$key says so when the OS could not open it', (tester) async {
        await pumpScan(tester, openSucceeds: false);
        await tester.tap(find.byKey(ValueKey(key)));
        await tester.pump();
        expect(find.text(l10n.openFailed), findsOneWidget);
      });
    }

    testWidgets('the notice goes when a later open works', (tester) async {
      var works = false;
      final c = ScanController(
        runScan: (_, _) async =>
            const ScanSucceeded('$outPath/codecensus-report.json'),
        outputRoot: Directory('/out-root'),
        createRunDir: (_) async => Directory(outPath),
        preflight: noPreflight,
        discardRun: noDiscard,
        readReport: (_) async => loadSummary('mixed-small'),
      );
      await tester.pumpWidget(
        CodecensusApp(
          controller: c,
          pickFolder: () async => folder,
          openLocation: (_) async => works,
        ),
      );
      await tester.tap(find.text(l10n.chooseFolder));
      await tester.pump();
      await tester.tap(find.text(l10n.startScan));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('open-folder')));
      await tester.pump();
      expect(find.text(l10n.openFailed), findsOneWidget);
      works = true;
      await tester.tap(find.byKey(const ValueKey('open-folder')));
      await tester.pump();
      expect(find.text(l10n.openFailed), findsNothing);
    });
  });
}
