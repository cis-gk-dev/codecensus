// The audit matrix of #71: every screen, in both languages, against 200%
// text scaling, the operating system's high-contrast mode, text contrast,
// labels on tap targets and tap target size. A cell of the table in
// docs/desktop-accessibility.md is one test here.
import 'package:codecensus_desktop/app_language.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'a11y_support.dart';

void main() {
  test('the long Japanese path is over 200 characters', () {
    expect(longJapanesePath.length, greaterThan(200));
  });

  testWidgets('the platform settings reach the app', (tester) async {
    useAccessibility(tester, textScale: 2, highContrast: true);
    late MediaQueryData media;
    await tester.pumpWidget(
      MaterialApp(
        home: Builder(
          builder: (context) {
            media = MediaQuery.of(context);
            return const SizedBox();
          },
        ),
      ),
    );
    expect(media.textScaler.scale(10), 20);
    expect(media.highContrast, isTrue);
  });

  for (final language in AppLanguage.values) {
    group(language.name, () {
      for (final screen in a11yScreens) {
        group(screen.name, () {
          testWidgets('layout at 200% text', (tester) async {
            useAccessibility(tester, textScale: 2);
            await screen.open(tester, language);
            await scrollThroughChecked(tester, language);
          });

          testWidgets('layout at 200% text in high contrast', (tester) async {
            useAccessibility(tester, textScale: 2, highContrast: true);
            await screen.open(tester, language);
            await scrollThroughChecked(tester, language);
          });

          testWidgets('text contrast in high contrast', (tester) async {
            useAccessibility(tester, highContrast: true);
            final handle = tester.ensureSemantics();
            await screen.open(tester, language);
            await scrollToTop(tester);
            await expectLater(tester, meetsGuideline(textContrastGuideline));
            handle.dispose();
          });

          testWidgets('every tap target is labeled', (tester) async {
            useAccessibility(tester);
            final handle = tester.ensureSemantics();
            await screen.open(tester, language);
            await expectLater(
              tester,
              meetsGuideline(labeledTapTargetGuideline),
            );
            handle.dispose();
          });

          testWidgets('tap targets are at least 48 by 48', (tester) async {
            useAccessibility(tester);
            final handle = tester.ensureSemantics();
            await screen.open(tester, language);
            await scrollToTop(tester);
            await expectLater(
              tester,
              meetsGuideline(androidTapTargetGuideline),
            );
            handle.dispose();
          });
        });
      }
    });
  }
}
