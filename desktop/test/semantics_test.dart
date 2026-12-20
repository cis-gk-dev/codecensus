@Skip('Not yet updated for the one-screen GUI; the owner skipped accessibility and keyboard checks for now.')
library;

// What a screen reader is told (#71): the name and role of each control, the
// headings, what is announced when something changes, and the row of a table
// read as columns and values. The guidelines in accessibility_test.dart find
// controls with no label; these check that the labels are the right ones.
import 'dart:ui' show Tristate;

import 'package:codecensus_desktop/app_language.dart';
import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter_test/flutter_test.dart';

import 'a11y_support.dart';
import 'localized_support.dart';

SemanticsData dataOf(WidgetTester tester, Finder finder) =>
    tester.getSemantics(finder).getSemanticsData();

/// The semantics of the button that shows [label].
SemanticsData buttonData(WidgetTester tester, String label) => dataOf(
  tester,
  find.ancestor(
    of: find.text(label),
    matching: find.byWidgetPredicate((w) => w is ButtonStyleButton),
  ),
);

A11yScreen screenNamed(String start) =>
    a11yScreens.firstWhere((s) => s.name.startsWith(start));

void main() {
  for (final language in AppLanguage.values) {
    final l10n = textsOf(language);

    group(language.name, () {
      testWidgets(
        'the folder and output buttons are buttons with their label',
        (tester) async {
          useAccessibility(tester);
          final handle = tester.ensureSemantics();
          await screenNamed('idle').open(tester, language);
          await reveal(tester, find.text(l10n.chooseFolder));
          for (final label in [l10n.chooseFolder, l10n.changeOutput]) {
            await reveal(tester, find.text(label));
            final data = buttonData(tester, label);
            expect(data.flagsCollection.isButton, isTrue, reason: label);
            expect(data.flagsCollection.isEnabled, Tristate.isTrue);
            expect(data.label, label);
            expect(data.hasAction(SemanticsAction.tap), isTrue);
          }
          handle.dispose();
        },
      );

      testWidgets('Start is a button that cannot be used before a folder is '
          'chosen', (tester) async {
        useAccessibility(tester);
        final handle = tester.ensureSemantics();
        await screenNamed('idle').open(tester, language);
        await reveal(tester, find.text(l10n.startScan));
        var data = buttonData(tester, l10n.startScan);
        expect(data.flagsCollection.isEnabled, Tristate.isFalse);
        expect(data.hasAction(SemanticsAction.tap), isFalse);

        await reveal(tester, find.text(l10n.chooseFolder));
        await tester.tap(find.text(l10n.chooseFolder));
        await tester.pump();
        data = buttonData(tester, l10n.startScan);
        expect(data.flagsCollection.isEnabled, Tristate.isTrue);
        expect(data.hasAction(SemanticsAction.tap), isTrue);
        handle.dispose();
      });

      testWidgets('the language switch is one named group whose names are '
          'spoken in their own language', (tester) async {
        useAccessibility(tester);
        final handle = tester.ensureSemantics();
        await screenNamed('idle').open(tester, language);
        expect(find.bySemanticsLabel(l10n.languageSwitchLabel), findsOneWidget);
        for (final option in AppLanguage.values) {
          final segment = dataOf(tester, find.text(option.nativeName));
          expect(segment.flagsCollection.isButton, isTrue);
          expect(segment.attributedLabel.string, option.nativeName);
          expect(
            segment.attributedLabel.attributes
                .whereType<LocaleStringAttribute>()
                .map((a) => a.locale),
            [option.locale],
          );
          // The current language says it is selected.
          expect(
            segment.flagsCollection.isSelected,
            option == language ? Tristate.isTrue : Tristate.isFalse,
          );
        }
        handle.dispose();
      });

      testWidgets('each section of the main screen is a heading', (
        tester,
      ) async {
        useAccessibility(tester);
        final handle = tester.ensureSemantics();
        await screenNamed('idle').open(tester, language);
        for (final heading in [l10n.folderHeading, l10n.outputHeading]) {
          await reveal(tester, find.text(heading));
          expect(
            dataOf(tester, find.text(heading)).flagsCollection.isHeader,
            isTrue,
            reason: heading,
          );
        }
        handle.dispose();
      });

      testWidgets('a scan in progress is announced once, not on every count', (
        tester,
      ) async {
        useAccessibility(tester);
        final handle = tester.ensureSemantics();
        await screenNamed('scanning').open(tester, language);
        await scrollToTop(tester);
        final label = dataOf(tester, find.text(l10n.scanning));
        expect(label.flagsCollection.isLiveRegion, isTrue);
        final count = dataOf(
          tester,
          find.byKey(const ValueKey('scan-progress')),
        );
        expect(count.flagsCollection.isLiveRegion, isFalse);
        handle.dispose();
      });

      testWidgets('a failure is announced when it appears', (tester) async {
        useAccessibility(tester);
        final handle = tester.ensureSemantics();
        await screenNamed('failed').open(tester, language);
        await scrollToTop(tester);
        final message = find.byWidgetPredicate(
          (w) => w is Text && w.data == l10n.failureScanFailed,
        );
        final data = dataOf(tester, message);
        expect(data.flagsCollection.isLiveRegion, isTrue);
        expect(data.flagsCollection.isHeader, isTrue);
        handle.dispose();
      });

      testWidgets('a finished scan is announced when the result appears', (
        tester,
      ) async {
        useAccessibility(tester);
        final handle = tester.ensureSemantics();
        await openResult(tester, language);
        await scrollToTop(tester);
        final data = dataOf(tester, find.text(l10n.scanResult));
        expect(data.flagsCollection.isLiveRegion, isTrue);
        expect(data.flagsCollection.isHeader, isTrue);
        handle.dispose();
      });

      group('the details tables', () {
        testWidgets('a search box has a name and says it is a text field', (
          tester,
        ) async {
          useAccessibility(tester);
          final handle = tester.ensureSemantics();
          await screenNamed('details').open(tester, language);
          final box = find.byKey(const ValueKey('search:coverage'));
          await reveal(tester, box);
          final data = dataOf(
            tester,
            find.descendant(of: box, matching: find.byType(EditableText)),
          );
          expect(data.flagsCollection.isTextField, isTrue);
          // The hint is what the screen reader says as the box's name.
          expect(data.label, l10n.tableSearchHint);
          handle.dispose();
        });

        testWidgets('the grid is a named stop and a row reads as columns and '
            'values', (tester) async {
          useAccessibility(tester);
          final handle = tester.ensureSemantics();
          await screenNamed('details').open(tester, language);
          final table = find.byKey(const ValueKey('table:coverage'));
          await reveal(tester, table);
          final grid = find.bySemanticsLabel(
            RegExp(RegExp.escape(l10n.tableGridLabel(l10n.coverageTableTitle))),
          );
          expect(grid, findsOneWidget);
          expect(
            dataOf(tester, grid).flagsCollection.isFocused,
            isNot(Tristate.none),
            reason: 'the grid takes the keyboard focus',
          );
          // The first row names each column before its value.
          final row = find.bySemanticsLabel(
            RegExp(': ${RegExp.escape(longJapanesePath)}'),
          );
          expect(row, findsWidgets);
          expect(
            dataOf(tester, row.first).label,
            allOf(contains(', '), contains(': ')),
          );
          handle.dispose();
        });

        testWidgets('the row count is announced when a search changes it', (
          tester,
        ) async {
          useAccessibility(tester);
          final handle = tester.ensureSemantics();
          await screenNamed('details').open(tester, language);
          final count = find.byKey(const ValueKey('table-count:coverage'));
          await reveal(tester, count);
          expect(dataOf(tester, count).flagsCollection.isLiveRegion, isTrue);
          handle.dispose();
        });
      });
    });
  }
}
