@Skip('Not yet updated for the one-screen GUI; the owner skipped accessibility and keyboard checks for now.')
library;

// The Tab cycle of every stage (#71): every control is reached on every
// pass, in both directions, and each one is scrolled fully into view when it
// takes the focus, with its ring. A lazily built page once dropped the
// controls above the visible area out of the cycle after the first pass.
import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'a11y_support.dart';
import 'localized_support.dart';
import 'support.dart';

/// Null when the focused control and its focus ring show whole: on the
/// window, and inside the page's scroll view when it is in one. A control
/// taller than the view (a details table at 200%) shows from its top.
String? focusOffScreen(WidgetTester tester) {
  final focused = FocusManager.instance.primaryFocus!;
  final box = focused.context!.findRenderObject()! as RenderBox;
  // The focus ring takes 5 px round the control.
  final ring = (box.localToGlobal(Offset.zero) & box.size).inflate(5);
  var view = Offset.zero & tester.view.physicalSize;
  final page = Scrollable.maybeOf(focused.context!);
  if (page != null) {
    final pageBox = page.context.findRenderObject()! as RenderBox;
    view = view.intersect(pageBox.localToGlobal(Offset.zero) & pageBox.size);
  }
  final shown = ring.height > view.height
      ? Rect.fromLTRB(ring.left, ring.top, ring.right, view.bottom)
      : ring;
  if (shown.left >= view.left - 0.5 &&
      shown.top >= view.top - 0.5 &&
      shown.right <= view.right + 0.5 &&
      shown.bottom <= view.bottom + 0.5) {
    return null;
  }
  return '$ring is not inside the view $view';
}

/// Presses Tab (or Shift+Tab) [count] times and returns each stop's label,
/// failing at the first stop that is not fully on screen.
Future<List<String>> pressTab(
  WidgetTester tester,
  int count, {
  bool backward = false,
}) async {
  final stops = <String>[];
  for (var i = 0; i < count; i++) {
    if (backward) await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    if (backward) await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await tester.pumpAndSettle();
    final label = focusLabel() ?? '<none>';
    stops.add(label);
    final off = focusOffScreen(tester);
    expect(off, isNull, reason: 'stop ${i + 1} "$label": $off (stops $stops)');
  }
  return stops;
}

/// Fails unless [finder] is wholly inside the page's scroll view.
void expectInView(WidgetTester tester, Finder finder, String reason) {
  final rect = tester.getRect(finder);
  final view = tester.getRect(find.byType(Scrollable).first);
  expect(
    rect.top >= view.top - 0.5 && rect.bottom <= view.bottom + 0.5,
    isTrue,
    reason: '$reason: $rect is not inside $view',
  );
}

void main() {
  for (final language in AppLanguage.values) {
    final l10n = textsOf(language);
    final cycle = [
      AppLanguage.ja.nativeName,
      AppLanguage.en.nativeName,
      l10n.newScan,
      l10n.openReport,
      l10n.openFolder,
      l10n.showDetails,
    ];

    for (final (partial, scale) in [
      (false, 1.0),
      (true, 1.0),
      (false, 2.0),
      (true, 2.0),
    ]) {
      testWidgets(
        '${language.name}: the result heading is in view after every scan '
        '(partial: $partial, ${scale * 100}% text)',
        (tester) async {
          useAccessibility(tester, textScale: scale);
          await pumpA11yApp(
            tester,
            fakeController(
              runScan: (_, _) async {
                await Future<void>.delayed(const Duration(seconds: 1));
                return ScanSucceeded(
                  '/out/codecensus-report.json',
                  partial: partial,
                );
              },
              readReport: (_) async => loadSummary('omissions'),
            ),
            language,
            picked: longJapanesePath,
          );
          final heading = find.text(l10n.doneTitle);
          // By keyboard: choose the folder, then start it. At large text
          // the setup is scrolled to its button by then.
          await tabTo(tester, l10n.chooseFolder);
          await tester.sendKeyEvent(LogicalKeyboardKey.enter);
          await tester.pumpAndSettle();
          for (var scan = 1; scan <= 3; scan++) {
            await tabTo(tester, l10n.startScan);
            await tester.sendKeyEvent(LogicalKeyboardKey.enter);
            await tester.pumpAndSettle();
            expectInView(tester, heading, 'after scan $scan');
            if (partial) {
              expectInView(
                tester,
                find.byKey(const ValueKey('partial-short')),
                'after scan $scan',
              );
            }
            // The person reads on, down to the report buttons, then starts
            // another scan of the same folder.
            await tabTo(tester, l10n.showDetails);
            await tester.pumpAndSettle();
            await tabTo(tester, l10n.newScan);
            await tester.sendKeyEvent(LogicalKeyboardKey.enter);
            await tester.pumpAndSettle();
            expect(find.byKey(const ValueKey('done-view')), findsNothing);
          }
        },
      );
    }

    for (final scale in [1.0, 2.0]) {
      group('${language.name}, ${scale * 100}% text', () {
        testWidgets('two Tab cycles forward reach every control in view', (
          tester,
        ) async {
          useAccessibility(tester, textScale: scale);
          await openResult(tester, language, partial: false);
          FocusManager.instance.primaryFocus?.unfocus();
          await tester.pump();
          expect(await pressTab(tester, cycle.length * 2), [
            ...cycle,
            ...cycle,
          ]);
        });

        testWidgets('two Tab cycles backward reach every control in view', (
          tester,
        ) async {
          useAccessibility(tester, textScale: scale);
          await openResult(tester, language, partial: false);
          FocusManager.instance.primaryFocus?.unfocus();
          await tester.pump();
          final reversed = cycle.reversed.toList();
          expect(await pressTab(tester, cycle.length * 2, backward: true), [
            ...reversed,
            ...reversed,
          ]);
        });

        // Every stage and dialog: the setup empty and chosen, the scan
        // running, the result with its details dialog, the failure, the
        // info dialogs.
        for (final screen in a11yScreens) {
          testWidgets('${screen.name}: two Tab cycles each way keep every '
              'stop, in view', (tester) async {
            useAccessibility(tester, textScale: scale);
            await screen.open(tester, language);
            final first = await tabStops(tester);
            expect(first, isNotEmpty);
            FocusManager.instance.primaryFocus?.unfocus();
            await scrollToTop(tester);
            expect(await pressTab(tester, first.length * 2), [
              ...first,
              ...first,
            ]);
            // Shift+Tab goes on from where the forward cycles ended.
            final reversed = first.reversed.toList();
            expect(await pressTab(tester, first.length * 2, backward: true), [
              ...reversed.skip(1),
              ...reversed,
              reversed.first,
            ]);
          });
        }
      });
    }
  }
}
