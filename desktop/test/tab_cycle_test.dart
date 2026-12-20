// The Tab cycle of the result screen (#71): every control is reached on
// every pass, in both directions, and each one is scrolled fully into view
// when it takes the focus. A lazily built page dropped the controls above
// the visible area out of the cycle after the first pass.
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
      l10n.viewSummary,
      l10n.viewDetails,
      l10n.openReport,
      l10n.openFolder,
      l10n.changeFolder,
      l10n.advancedSettingsTitle,
      l10n.changeOutput,
      l10n.outputAboutFiles,
      l10n.startScan,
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
          final heading = find.text(
            partial ? l10n.partialTitle : l10n.scanResult,
          );
          // By keyboard: choose the folder, then start from the bar.
          await tabTo(tester, l10n.chooseFolder);
          await tester.sendKeyEvent(LogicalKeyboardKey.enter);
          await tester.pumpAndSettle();
          for (var scan = 1; scan <= 3; scan++) {
            await tabTo(tester, l10n.startScan);
            await tester.sendKeyEvent(LogicalKeyboardKey.enter);
            await tester.pumpAndSettle();
            expectInView(tester, heading, 'after scan $scan');
            // The person reads on, down to the folder, before the next scan.
            await tabTo(tester, l10n.changeFolder);
            await tester.pumpAndSettle();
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

        testWidgets('the details view keeps every stop on every cycle', (
          tester,
        ) async {
          useAccessibility(tester, textScale: scale);
          await a11yScreens
              .firstWhere((s) => s.name == 'details, plain, long values')
              .open(tester, language);
          final first = await tabStops(tester);
          expect(first, containsAll(['search:coverage', l10n.startScan]));
          FocusManager.instance.primaryFocus?.unfocus();
          await tester.pump();
          expect(await pressTab(tester, first.length * 2), [
            ...first,
            ...first,
          ]);
          final reversed = first.reversed.toList();
          expect(await pressTab(tester, first.length * 2, backward: true), [
            ...reversed.skip(1),
            ...reversed,
            reversed.first,
          ]);
        });
      });
    }
  }
}
