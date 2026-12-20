// The names setting on the one screen: what the user sees of the level before
// a scan, the question before a `plain` scan, and that nothing outlives it.
import 'dart:io';

import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:codecensus_desktop/ui/privacy_choice.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'details_support.dart';
import 'localized_support.dart';
import 'support.dart';

final l10n = textsOf(AppLanguage.ja);
final dialog = find.byKey(const ValueKey('plain-confirmation'));
final current = find.byKey(const ValueKey('privacy-current'));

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

/// The app in Japanese at the default window, with a folder chosen.
Future<void> pumpChosen(WidgetTester tester, ScanController controller) async {
  useDefaultWindow(tester);
  await pumpApp(
    tester,
    controller,
    unsavedLanguage(AppLanguage.ja),
    picked: '/data/in',
  );
  await tester.tap(find.text(l10n.chooseFolder));
  await tester.pump();
}

/// What the line under the level shows.
String currentText(WidgetTester tester) => textsIn(tester, current).single;

/// The notes the about-names dialog holds, then closes it.
Future<Set<String>> aboutNames(WidgetTester tester) async {
  final info = await openInfo(tester, 'about-names');
  final notes = textsIn(tester, info);
  await closeInfo(tester, l10n);
  return notes;
}

void main() {
  setUp(() {
    requests = [];
    runFolders = 0;
  });

  group('the choice', () {
    testWidgets('lists the three levels, with hashed selected and shown', (
      tester,
    ) async {
      await pumpChosen(tester, newController());
      for (final level in Privacy.values) {
        expect(find.byKey(ValueKey('privacy-${level.cliValue}')), findsOne);
      }
      expect(selectedLevel(tester), Privacy.hashed);
      expect(currentText(tester), contains(l10n.levelHashedHint));
      expect(await aboutNames(tester), contains(l10n.privacyNotSaved));
    });

    testWidgets('the line under it follows the level, and shows what the '
        'report prints for the example path', (tester) async {
      await pumpChosen(tester, newController());
      expect(currentText(tester), contains(l10n.privacyExamplePath));
      expect(currentText(tester), contains(privacyExampleHashed));

      await pickLevel(tester, Privacy.aggregate);
      expect(currentText(tester), l10n.levelAggregateHint);
      expect(currentText(tester), isNot(contains(l10n.privacyExamplePath)));

      await pickLevel(tester, Privacy.plain);
      expect(currentText(tester), contains(l10n.levelPlainHint));
      expect(currentText(tester), contains(l10n.privacyExamplePath));
      expect(currentText(tester), isNot(contains(privacyExampleHashed)));
    });

    testWidgets('the notes in the dialog follow the level', (tester) async {
      await pumpChosen(tester, newController());
      var notes = await aboutNames(tester);
      expect(
        notes,
        containsAll([
          l10n.privacyContents,
          l10n.privacyHashedLead,
          l10n.privacyHashedLinkable,
          l10n.privacyHashedClear,
        ]),
      );
      expect(notes, isNot(contains(l10n.privacyAggregateLead)));
      expect(notes, isNot(contains(l10n.privacyPlainLead)));

      await pickLevel(tester, Privacy.aggregate);
      notes = await aboutNames(tester);
      expect(
        notes,
        containsAll([l10n.privacyAggregateLead, l10n.privacyAggregateClear]),
      );
      expect(notes, isNot(contains(l10n.privacyHashedLead)));
      expect(notes, isNot(contains(l10n.privacyHashedClear)));

      await pickLevel(tester, Privacy.plain);
      notes = await aboutNames(tester);
      expect(
        notes,
        containsAll([l10n.privacyPlainLead, l10n.privacyPlainAuthors]),
      );
      expect(notes, isNot(contains(l10n.privacyAggregateLead)));
      expect(notes, contains(l10n.privacyNotSaved));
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
      await pumpChosen(tester, c);
      await pickLevel(tester, Privacy.aggregate);
      await tester.tap(find.text(l10n.startScan));
      await tester.pump();
      expect(c.state, isA<Scanning>());
      expect(
        tester
            .widget<SegmentedButton<Privacy>>(
              find.byKey(const ValueKey('privacy-choice')),
            )
            .onSelectionChanged,
        isNull,
      );
      await tester.tap(find.byKey(const ValueKey('privacy-plain')));
      await tester.pump();
      expect(c.privacy, Privacy.hashed);
      expect(selectedLevel(tester), Privacy.hashed);
      expect(dialog, findsNothing);
      await c.cancel();
      await tester.pumpAndSettle();
    });
  });

  group('a plain scan', () {
    testWidgets('asks first, saying what the report will hold', (tester) async {
      await pumpChosen(tester, newController());
      await pickLevel(tester, Privacy.plain);
      await pressStart(tester, l10n);
      expect(dialog, findsOneWidget);
      for (final text in [
        l10n.plainConfirmTitle,
        l10n.plainConfirmBody,
        l10n.plainConfirmAsk,
      ]) {
        expect(
          find.descendant(of: dialog, matching: find.text(text)),
          findsOneWidget,
        );
      }
      expect(requests, isEmpty);
      expect(runFolders, 0);
    });

    testWidgets('cancelling starts no scan, creates no folder and leaves '
        'hashed', (tester) async {
      final c = newController();
      await pumpChosen(tester, c);
      await pickLevel(tester, Privacy.plain);
      await pressStart(tester, l10n);
      await tester.tap(find.text(l10n.plainConfirmCancel));
      await tester.pumpAndSettle();
      expect(dialog, findsNothing);
      expect(requests, isEmpty);
      expect(runFolders, 0);
      expect(c.state, isA<FolderChosen>());
      expect(c.privacy, Privacy.hashed);
      expect(selectedLevel(tester), Privacy.hashed);
      expect(currentText(tester), contains(l10n.levelHashedHint));
    });

    testWidgets('Escape cancels it too', (tester) async {
      final c = newController();
      await pumpChosen(tester, c);
      await pickLevel(tester, Privacy.plain);
      await pressStart(tester, l10n);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(dialog, findsNothing);
      expect(requests, isEmpty);
      expect(c.privacy, Privacy.hashed);
    });

    testWidgets('Enter alone does not confirm: cancel has the focus', (
      tester,
    ) async {
      await pumpChosen(tester, newController());
      await pickLevel(tester, Privacy.plain);
      await pressStart(tester, l10n);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(requests, isEmpty);
    });

    testWidgets('confirming scans with --confirm-plain, and the details '
        'show plain', (tester) async {
      final c = newController();
      await pumpChosen(tester, c);
      await pickLevel(tester, Privacy.plain);
      await pressStart(tester, l10n);
      await tester.tap(find.text(l10n.plainConfirmOk));
      await tester.pumpAndSettle();

      expect(requests, hasLength(1));
      expect(requests.single.privacy, Privacy.plain);
      expect(
        ScannerProcess.arguments(requests.single),
        contains('--confirm-plain'),
      );
      expect(c.state, isA<Succeeded>());
      await openDetails(tester);
      final banner = find.byKey(const ValueKey('result-privacy-banner'));
      expect(banner, findsOneWidget);
      expect(
        find.descendant(
          of: banner,
          matching: find.text('${l10n.privacyLevel}: plain'),
        ),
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
      await pumpChosen(tester, c);
      await pickLevel(tester, Privacy.plain);
      await pressStart(tester, l10n);
      await tester.tap(find.text(l10n.plainConfirmOk));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('new-scan')));
      await tester.pumpAndSettle();
      expect(selectedLevel(tester), Privacy.hashed);
      expect(currentText(tester), contains(l10n.levelHashedHint));

      await pickLevel(tester, Privacy.plain);
      await pressStart(tester, l10n);
      expect(dialog, findsOneWidget, reason: 'asked again');
      expect(requests, hasLength(1), reason: 'nothing started yet');
      await tester.tap(find.text(l10n.plainConfirmOk));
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
      await pumpChosen(tester, c);
      await pickLevel(tester, Privacy.plain);
      await pressStart(tester, l10n);
      await tester.tap(find.text(l10n.plainConfirmOk));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('new-scan')));
      await tester.pumpAndSettle();

      await pressStart(tester, l10n);
      expect(dialog, findsNothing);
      expect(requests, hasLength(2));
      expect(requests.last.privacy, Privacy.hashed);
      expect(
        ScannerProcess.arguments(requests.last),
        isNot(contains('--confirm-plain')),
      );
      await openDetails(tester);
      expect(
        find.descendant(
          of: find.byKey(const ValueKey('result-privacy-banner')),
          matching: find.text('${l10n.privacyLevel}: hashed'),
        ),
        findsOneWidget,
      );
    });

    testWidgets('after an app restart the level is hashed and nothing '
        'asks', (tester) async {
      final first = newController();
      await pumpChosen(tester, first);
      await pickLevel(tester, Privacy.plain);
      await pressStart(tester, l10n);
      await tester.tap(find.text(l10n.plainConfirmOk));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('new-scan')));
      await tester.pumpAndSettle();
      await pickLevel(tester, Privacy.plain);

      // A new process: a new controller, and no storage to read from.
      await tester.pumpWidget(const SizedBox.shrink());
      final second = newController();
      await pumpChosen(tester, second);
      expect(second.privacy, Privacy.hashed);
      expect(selectedLevel(tester), Privacy.hashed);
      expect(currentText(tester), contains(l10n.levelHashedHint));
      await pressStart(tester, l10n);
      expect(dialog, findsNothing);
      expect(requests.last.privacy, Privacy.hashed);
    });
  });

  group('the details', () {
    for (final level in [Privacy.aggregate, Privacy.hashed]) {
      testWidgets('name the ${level.cliValue} level', (tester) async {
        await pumpChosen(tester, newController());
        await pickLevel(tester, level);
        await pressStart(tester, l10n);
        expect(dialog, findsNothing);
        expect(requests.single.privacy, level);
        await openDetails(tester);
        expect(
          find.descendant(
            of: find.byKey(const ValueKey('result-privacy-banner')),
            matching: find.text('${l10n.privacyLevel}: ${level.cliValue}'),
          ),
          findsOneWidget,
        );
      });
    }
  });
}
