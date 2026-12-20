@Skip('Not yet updated for the one-screen GUI; the owner skipped accessibility and keyboard checks for now.')
library;

// A value the grid cannot show whole, such as a 200-character Japanese path
// (#71), can still be read in full: a tooltip on hover, selecting and copying
// it, and, for the keyboard, the arrow keys on the grid.
import 'package:codecensus_desktop/app_language.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'a11y_support.dart';
import 'localized_support.dart';

Future<void> openLongValues(WidgetTester tester, AppLanguage language) async {
  await a11yScreens
      .firstWhere((s) => s.name.startsWith('details'))
      .open(tester, language);
  await scrollToTop(tester);
}

/// The text in the first row of the coverage table: the long path.
Finder pathCell() => find.descendant(
  of: find.byKey(const ValueKey('table:coverage')),
  matching: find.byWidgetPredicate(
    (w) => w is Text && w.data == longJapanesePath,
  ),
);

void main() {
  for (final language in AppLanguage.values) {
    group(language.name, () {
      testWidgets('a long value is ellipsized in the cell and whole in a '
          'tooltip', (tester) async {
        useAccessibility(tester);
        await openLongValues(tester, language);
        await reveal(tester, pathCell());
        final text = tester.widget<Text>(pathCell());
        expect(text.overflow, TextOverflow.ellipsis);
        expect(
          find.ancestor(
            of: pathCell(),
            matching: find.byWidgetPredicate(
              (w) => w is Tooltip && w.message == longJapanesePath,
            ),
          ),
          findsOneWidget,
        );

        // Hovering shows it, in full, over the grid.
        final inGrid = find.text(longJapanesePath).evaluate().length;
        final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
        addTearDown(mouse.removePointer);
        await mouse.addPointer(location: Offset.zero);
        await mouse.moveTo(tester.getCenter(pathCell()));
        await tester.pump(const Duration(milliseconds: 600));
        await tester.pump();
        expect(find.text(longJapanesePath), findsNWidgets(inGrid + 1));
        // The tooltip wraps the value over several lines instead of cutting
        // it: it is the one copy of the path with no line limit.
        final whole = find
            .byWidgetPredicate(
              (w) =>
                  w is RichText &&
                  w.maxLines == null &&
                  w.text.toPlainText() == longJapanesePath,
            )
            .evaluate();
        expect(whole, hasLength(1));
        final paragraph = whole.single.renderObject! as RenderParagraph;
        expect(paragraph.didExceedMaxLines, isFalse);
        expect(
          paragraph.size.height,
          greaterThan(paragraph.preferredLineHeight),
        );
      });

      testWidgets('select all and copy put the whole value on the clipboard', (
        tester,
      ) async {
        useAccessibility(tester);
        String? copied;
        tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          (call) async {
            if (call.method == 'Clipboard.setData') {
              copied = (call.arguments as Map)['text'] as String?;
            }
            return null;
          },
        );
        addTearDown(
          () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
            SystemChannels.platform,
            null,
          ),
        );
        await openLongValues(tester, language);
        await reveal(tester, pathCell());
        // Tab from the table's search box to the grid.
        await tabTo(tester, 'search:coverage');
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump();
        await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyA);
        await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
        await tester.pump();
        expect(copied, contains(longJapanesePath));
      });

      testWidgets('the grid scrolls by keyboard once Tab reaches it', (
        tester,
      ) async {
        useAccessibility(tester);
        await openLongValues(tester, language);
        await reveal(tester, find.byKey(const ValueKey('table:dependencies')));
        final grid = find.descendant(
          of: find.byKey(const ValueKey('table:dependencies')),
          matching: find.byType(Scrollable),
        );
        ScrollPosition vertical() => tester
            .stateList<ScrollableState>(grid)
            .map((s) => s.position)
            .firstWhere((p) => p.axis == Axis.vertical);
        expect(vertical().maxScrollExtent, greaterThan(0));

        await tabTo(tester, 'search:dependencies');
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump();
        expect(vertical().pixels, 0);

        await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
        await tester.pump();
        final oneRow = vertical().pixels;
        expect(oneRow, greaterThan(0));
        await tester.sendKeyEvent(LogicalKeyboardKey.pageDown);
        await tester.pump();
        expect(vertical().pixels, greaterThan(oneRow));
        await tester.sendKeyEvent(LogicalKeyboardKey.end);
        await tester.pump();
        expect(vertical().pixels, vertical().maxScrollExtent);
        await tester.sendKeyEvent(LogicalKeyboardKey.home);
        await tester.pump();
        expect(vertical().pixels, 0);
      });

      testWidgets('at 200% text the second column shows beside a wide first '
          'one', (tester) async {
        useAccessibility(tester, textScale: 2);
        await openLongValues(tester, language);
        final l10n = textsOf(language);
        for (final (table, second) in [
          ('coverage', l10n.columnStatus),
          ('dependencies', l10n.columnRole),
        ]) {
          final grid = find.byKey(ValueKey('table:$table'));
          final header = find.descendant(of: grid, matching: find.text(second));
          // The page scrolls; the table stays where it starts sideways.
          final area = find.descendant(
            of: grid,
            matching: find.byType(SelectionArea),
          );
          await reveal(tester, area);
          final box = tester.getRect(area);
          final text = tester.getRect(header);
          expect(
            text.left >= box.left && text.right <= box.right,
            isTrue,
            reason: '$table: "$second" at $text, table $box',
          );
        }
      });
    });
  }
}
