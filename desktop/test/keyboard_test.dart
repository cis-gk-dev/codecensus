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
        expect(await tabStops(tester), [
          AppLanguage.ja.nativeName,
          AppLanguage.en.nativeName,
          l10n.chooseFolder,
          l10n.advancedSettingsTitle,
          l10n.changeOutput,
          l10n.outputAboutFiles,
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
          l10n.advancedSettingsTitle,
          l10n.changeOutput,
          l10n.outputAboutFiles,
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
        expect(find.textContaining('/data/案件 A'), findsOneWidget);
        // Space starts the scan.
        await tabTo(tester, l10n.startScan);
        await press(tester, LogicalKeyboardKey.space);
        await tester.pumpAndSettle();
        expect(find.text(l10n.scanResult), findsOneWidget);
        // Enter opens the report; Space opens the folder.
        await tabTo(tester, l10n.openReport);
        await press(tester, LogicalKeyboardKey.enter);
        await tester.pump();
        expect(opened.single.path, endsWith('codecensus-report.html'));
        await tabTo(tester, l10n.openFolder);
        await press(tester, LogicalKeyboardKey.space);
        await tester.pump();
        expect(opened.last.path, '/out');
      });

      testWidgets('the details switch and its views work by keyboard', (
        tester,
      ) async {
        useAccessibility(tester);
        await openResult(
          tester,
          language,
          summary: 'mixed-small',
          partial: false,
        );
        await scrollToTop(tester);
        // The segments of the toggle are the second and third stops after
        // the language switch.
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
      });

      testWidgets('the arrow keys move through the privacy levels', (
        tester,
      ) async {
        useAccessibility(tester);
        final controller = fakeController();
        await pumpA11yApp(tester, controller, language);
        await tabTo(tester, l10n.advancedSettingsTitle);
        await press(tester, LogicalKeyboardKey.enter);
        await tester.pumpAndSettle();
        // Like any radio group, Tab stops on the chosen level and the arrow
        // keys choose another.
        await tabTo(tester, privacyNameOf(language, Privacy.hashed));
        await press(tester, LogicalKeyboardKey.arrowDown);
        expect(controller.privacy, Privacy.aggregate);
        await press(tester, LogicalKeyboardKey.arrowDown);
        expect(controller.privacy, Privacy.plain);
      });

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
          expect(find.text(l10n.scanResult), findsNothing);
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
              for (final stop in stops) {
                await tabTo(tester, stop);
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
            .firstWhere((s) => s.name == 'details, plain, long values')
            .open(tester, language);
        await scrollToTop(tester);
        // The details are showing: their search boxes are in the order and
        // the summary's own button for the output folder is not.
        var stops = await tabStops(tester);
        expect(stops, contains('search:coverage'));
        expect(stops, isNot(contains(l10n.openFolder)));

        // Back to the summary: the tables and their search boxes are out.
        await scrollToTop(tester);
        await tester.tap(find.text(l10n.viewSummary));
        await tester.pumpAndSettle();
        await scrollToTop(tester);
        stops = await tabStops(tester);
        expect(stops.where((s) => s.startsWith('search:')), isEmpty);
        expect(stops, contains(l10n.openFolder));
      });
    });
  }
}

String privacyNameOf(AppLanguage language, Privacy level) {
  final l10n = textsOf(language);
  return switch (level) {
    Privacy.aggregate => l10n.privacyNameAggregate,
    Privacy.hashed => l10n.privacyNameHashed,
    Privacy.plain => l10n.privacyNamePlain,
  };
}
