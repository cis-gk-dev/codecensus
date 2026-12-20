@Skip('Not yet updated for the one-screen GUI; the owner skipped accessibility and keyboard checks for now.')
library;

// Keyboard operation (#71): Tab reaches every action in reading order, Enter
// and Space activate, Escape closes a dialog, the focus is visible, nothing
// hidden takes the focus, and a whole scan runs without the mouse.
import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:codecensus_desktop/ui/details_view.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'a11y_support.dart';
import 'localized_support.dart';
import 'support.dart';

Future<void> press(WidgetTester tester, LogicalKeyboardKey key) async {
  await tester.sendKeyEvent(key);
  await tester.pump();
}

void main() {
  for (final language in AppLanguage.values) {
    final l10n = textsOf(language);

    group(language.name, () {
      testWidgets('Tab reaches every action of the idle screen in order', (
        tester,
      ) async {
        useAccessibility(tester);
        await pumpA11yApp(tester, fakeController(), language);
        // The three levels are three stops, like the two languages.
        expect(await tabStops(tester), [
          AppLanguage.ja.nativeName,
          AppLanguage.en.nativeName,
          l10n.chooseFolder,
          l10n.levelHashed,
          l10n.levelAggregate,
          l10n.levelPlain,
          'about-names',
          l10n.changeShort,
          'about-output',
        ]);
      });

      testWidgets('Tab reaches the start button once a folder is chosen', (
        tester,
      ) async {
        useAccessibility(tester);
        await pumpA11yApp(tester, fakeController(), language);
        await tabTo(tester, l10n.chooseFolder);
        await press(tester, LogicalKeyboardKey.enter);
        await tester.pump();
        // The chosen folder's button shows "change"; a screen reader still
        // hears what it does.
        expect(await tabStops(tester), [
          AppLanguage.ja.nativeName,
          AppLanguage.en.nativeName,
          l10n.changeFolder,
          l10n.levelHashed,
          l10n.levelAggregate,
          l10n.levelPlain,
          'about-names',
          l10n.changeShort,
          'about-output',
          l10n.startScan,
        ]);
      });

      testWidgets('a whole scan, from the folder to the report, by keyboard', (
        tester,
      ) async {
        useAccessibility(tester);
        final opened = <Uri>[];
        await pumpA11yApp(
          tester,
          fakeController(
            runScan: (_, _) async =>
                const ScanSucceeded('/out/codecensus-report.json'),
            readReport: (_) async => loadSummary('mixed-small'),
          ),
          language,
          picked: '/data/案件 A',
          onOpen: opened.add,
        );
        // Enter picks the folder.
        await tabTo(tester, l10n.chooseFolder);
        await press(tester, LogicalKeyboardKey.enter);
        await tester.pump();
        expect(find.byKey(const ValueKey('selected-folder')), findsOneWidget);
        expect(find.textContaining('/data/案件 A'), findsOneWidget);
        // Space starts the scan.
        await tabTo(tester, l10n.startScan);
        await press(tester, LogicalKeyboardKey.space);
        await tester.pumpAndSettle();
        expect(find.byKey(const ValueKey('done-view')), findsOneWidget);
        // Enter opens the report; Space opens the folder.
        await tabTo(tester, l10n.openReport);
        await press(tester, LogicalKeyboardKey.enter);
        await tester.pump();
        expect(opened.single.path, endsWith('codecensus-report.html'));
        await tabTo(tester, l10n.openFolder);
        await press(tester, LogicalKeyboardKey.space);
        await tester.pump();
        expect(opened.last.path, '/out');
        // And another scan of the same folder, back at the setup.
        await tabTo(tester, l10n.newScan);
        await press(tester, LogicalKeyboardKey.enter);
        await tester.pumpAndSettle();
        expect(find.byKey(const ValueKey('done-view')), findsNothing);
        expect(find.textContaining('/data/案件 A'), findsOneWidget);
      });

      testWidgets('the details dialog and its views work by keyboard', (
        tester,
      ) async {
        useAccessibility(tester);
        await openResult(
          tester,
          language,
          summary: 'mixed-small',
          partial: false,
        );
        await tabTo(tester, l10n.showDetails);
        await press(tester, LogicalKeyboardKey.enter);
        await tester.pumpAndSettle();
        expect(find.byKey(const ValueKey('details-dialog')), findsOneWidget);
        // Tab stays inside the dialog: the page behind has no stops.
        expect(await tabStops(tester), isNot(contains(l10n.newScan)));
        await tabTo(tester, l10n.viewDetails);
        await press(tester, LogicalKeyboardKey.space);
        await tester.pump();
        // Hidden views are offstage, so finding the details view means it
        // is showing.
        expect(find.byType(DetailsView), findsOneWidget);
        await tabTo(tester, l10n.viewSummary);
        await press(tester, LogicalKeyboardKey.enter);
        await tester.pump();
        expect(find.byType(DetailsView), findsNothing);
        // Escape closes it and the focus goes back to what opened it.
        await press(tester, LogicalKeyboardKey.escape);
        await tester.pumpAndSettle();
        expect(find.byKey(const ValueKey('details-dialog')), findsNothing);
        expect(focusLabel(), l10n.showDetails);
      });

      testWidgets('Tab and Space or Enter choose a privacy level', (
        tester,
      ) async {
        useAccessibility(tester);
        final controller = fakeController();
        await pumpA11yApp(tester, controller, language);
        expect(controller.privacy, Privacy.hashed);
        await tabTo(tester, l10n.levelAggregate);
        await press(tester, LogicalKeyboardKey.space);
        expect(controller.privacy, Privacy.aggregate);
        await tabTo(tester, l10n.levelPlain);
        await press(tester, LogicalKeyboardKey.enter);
        expect(controller.privacy, Privacy.plain);
        await tabTo(tester, l10n.levelHashed);
        await press(tester, LogicalKeyboardKey.space);
        expect(controller.privacy, Privacy.hashed);
      });

      for (final (button, about) in [
        ('about-names', 'names'),
        ('about-output', 'output'),
      ]) {
        testWidgets('the $about info button opens its note: Close has the '
            'focus, Enter and Escape close it', (tester) async {
          useAccessibility(tester);
          await pumpA11yApp(tester, fakeController(), language);
          for (final key in [
            LogicalKeyboardKey.enter,
            LogicalKeyboardKey.escape,
          ]) {
            await tabTo(tester, button);
            await press(tester, LogicalKeyboardKey.enter);
            await tester.pumpAndSettle();
            expect(find.byKey(const ValueKey('info-dialog')), findsOneWidget);
            expect(focusLabel(), l10n.closeDialog);
            expect(await tabStops(tester), [l10n.closeDialog]);
            await tabTo(tester, l10n.closeDialog);
            await press(tester, key);
            await tester.pumpAndSettle();
            expect(find.byKey(const ValueKey('info-dialog')), findsNothing);
            // Escape, or Enter on Close, ends where it started.
            expect(focusLabel(), button);
          }
        });
      }

      testWidgets('Space on a language switches it', (tester) async {
        useAccessibility(tester);
        await pumpA11yApp(tester, fakeController(), language);
        final other = language == AppLanguage.ja
            ? AppLanguage.en
            : AppLanguage.ja;
        await tabTo(tester, other.nativeName);
        await press(tester, LogicalKeyboardKey.space);
        await tester.pump();
        expect(find.text(textsOf(other).chooseFolder), findsOneWidget);
      });

      group('the plain-text question', () {
        Future<void> openQuestion(WidgetTester tester) async {
          useAccessibility(tester);
          await a11yScreens
              .firstWhere((s) => s.name == 'plain confirmation dialog')
              .open(tester, language);
        }

        testWidgets('Escape closes it and starts nothing', (tester) async {
          await openQuestion(tester);
          expect(
            find.byKey(const ValueKey('plain-confirmation')),
            findsOneWidget,
          );
          await press(tester, LogicalKeyboardKey.escape);
          await tester.pumpAndSettle();
          expect(
            find.byKey(const ValueKey('plain-confirmation')),
            findsNothing,
          );
          expect(find.byKey(const ValueKey('done-view')), findsNothing);
          expect(find.text(l10n.scanning), findsNothing);
        });

        testWidgets('Enter at once cancels: Cancel has the focus', (
          tester,
        ) async {
          await openQuestion(tester);
          expect(focusLabel(), l10n.plainConfirmCancel);
          await press(tester, LogicalKeyboardKey.enter);
          await tester.pumpAndSettle();
          expect(
            find.byKey(const ValueKey('plain-confirmation')),
            findsNothing,
          );
          expect(find.text(l10n.scanning), findsNothing);
        });

        testWidgets('Tab stays inside the dialog', (tester) async {
          await openQuestion(tester);
          final stops = await tabStops(tester);
          expect(
            stops,
            unorderedEquals([l10n.plainConfirmCancel, l10n.plainConfirmOk]),
          );
        });

        testWidgets('Tab then Enter confirms', (tester) async {
          await openQuestion(tester);
          await tabTo(tester, l10n.plainConfirmOk);
          await press(tester, LogicalKeyboardKey.enter);
          await tester.pumpAndSettle();
          expect(
            find.byKey(const ValueKey('plain-confirmation')),
            findsNothing,
          );
        });
      });

      // Every Tab stop of every screen, in the normal and the high-contrast
      // theme: the indicator changes a 2 px line round the control by 3:1.
      // The stops are walked one Tab at a time, because two stops can read
      // the same ("Change" for the folder and for the output).
      for (final highContrast in [false, true]) {
        for (final screen in a11yScreens) {
          testWidgets(
            'the focus is clearly visible on every stop: ${screen.name}'
            '${highContrast ? ', high contrast' : ''}',
            (tester) async {
              useAccessibility(tester, highContrast: highContrast);
              await screen.open(tester, language);
              final stops = await tabStops(tester);
              expect(stops, isNotEmpty);
              FocusManager.instance.primaryFocus?.unfocus();
              await scrollToTop(tester);
              for (final (i, stop) in stops.indexed) {
                await tester.sendKeyEvent(LogicalKeyboardKey.tab);
                await tester.pump();
                expect(focusLabel(), stop, reason: 'stop ${i + 1}');
                expect(
                  await focusProblem(tester),
                  isNull,
                  reason: 'focus indicator on "$stop" (stops $stops)',
                );
              }
            },
          );
        }
      }

      testWidgets('Tab never lands on a view that is hidden', (tester) async {
        useAccessibility(tester);
        await a11yScreens
            .firstWhere((s) => s.name == 'details dialog, plain, long values')
            .open(tester, language);
        // The details are showing: their search boxes are in the order and
        // the summary's own button for the output folder is not.
        var stops = await tabStops(tester);
        expect(stops, contains('search:coverage'));
        expect(stops, isNot(contains(l10n.openFolder)));

        // Back to the summary: the tables and their search boxes are out.
        await scrollToTop(tester);
        await tester.tap(
          find
              .descendant(
                of: find.byKey(const ValueKey('details-dialog')),
                matching: find.text(l10n.viewSummary),
              )
              .last,
        );
        await tester.pumpAndSettle();
        stops = await tabStops(tester);
        expect(stops.where((s) => s.startsWith('search:')), isEmpty);
        expect(stops, contains(l10n.openFolder));
      });
    });
  }
}
