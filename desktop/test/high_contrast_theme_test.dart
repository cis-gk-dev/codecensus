// The colors the app uses when the operating system asks for more contrast
// (#71). The widget guideline checks the text it can see on each screen; this
// checks the pairs themselves, so a pair no screen shows yet is covered too,
// and that the app really picks the high-contrast theme.
import 'dart:math' as math;

import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/ui/app_theme.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'a11y_support.dart';
import 'localized_support.dart';

/// WCAG 2.x contrast ratio, from 1 to 21.
double ratio(Color a, Color b) {
  final la = a.computeLuminance();
  final lb = b.computeLuminance();
  return (math.max(la, lb) + 0.05) / (math.min(la, lb) + 0.05);
}

/// The text pairs of the scheme, each text color on the surface it is
/// drawn on.
Map<String, (Color, Color)> textPairs(ColorScheme c) => {
  'onSurface on surface': (c.onSurface, c.surface),
  'onSurfaceVariant on surface': (c.onSurfaceVariant, c.surface),
  'onPrimary on primary': (c.onPrimary, c.primary),
  'primary on surface': (c.primary, c.surface),
  'onPrimaryContainer on primaryContainer': (
    c.onPrimaryContainer,
    c.primaryContainer,
  ),
  'onSecondaryContainer on secondaryContainer': (
    c.onSecondaryContainer,
    c.secondaryContainer,
  ),
  'onErrorContainer on errorContainer': (c.onErrorContainer, c.errorContainer),
  'error on surface': (c.error, c.surface),
};

void main() {
  for (final brightness in Brightness.values) {
    group(brightness.name, () {
      test('text is at least 4.5:1 at the normal contrast', () {
        final scheme = appTheme(brightness: brightness).colorScheme;
        for (final MapEntry(:key, :value) in textPairs(scheme).entries) {
          expect(
            ratio(value.$1, value.$2),
            greaterThanOrEqualTo(4.5),
            reason: key,
          );
        }
      });

      test('text is at least 7:1 at high contrast', () {
        final scheme = appTheme(
          brightness: brightness,
          highContrast: true,
        ).colorScheme;
        for (final MapEntry(:key, :value) in textPairs(scheme).entries) {
          expect(
            ratio(value.$1, value.$2),
            greaterThanOrEqualTo(7),
            reason: key,
          );
        }
      });

      test('the edges of tables and banners are at least 3:1 at high '
          'contrast, and as strong as the text', () {
        final scheme = appTheme(
          brightness: brightness,
          highContrast: true,
        ).colorScheme;
        expect(ratio(scheme.outlineVariant, scheme.surface), greaterThan(7));
        expect(ratio(scheme.outline, scheme.surface), greaterThanOrEqualTo(3));
        // The focus ring and the drop zone's border.
        expect(ratio(scheme.primary, scheme.surface), greaterThanOrEqualTo(3));
      });
    });
  }

  test('high contrast changes the colors', () {
    expect(
      appTheme(highContrast: true).colorScheme.onSurface,
      isNot(appTheme().colorScheme.onSurface),
    );
    expect(
      ratio(
        appTheme(highContrast: true).colorScheme.outlineVariant,
        appTheme(highContrast: true).colorScheme.surface,
      ),
      greaterThan(
        ratio(
          appTheme().colorScheme.outlineVariant,
          appTheme().colorScheme.surface,
        ),
      ),
    );
  });

  group('the app', () {
    Future<ColorScheme> schemeShown(
      WidgetTester tester, {
      required bool highContrast,
      Brightness brightness = Brightness.light,
    }) async {
      useAccessibility(tester, highContrast: highContrast);
      tester.platformDispatcher.platformBrightnessTestValue = brightness;
      addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);
      await pumpA11yApp(tester, fakeController(), AppLanguage.en);
      return Theme.of(
        tester.element(find.text(textsOf(AppLanguage.en).chooseFolder)),
      ).colorScheme;
    }

    testWidgets('uses the normal colors when the system does not ask', (
      tester,
    ) async {
      expect(
        await schemeShown(tester, highContrast: false),
        appTheme().colorScheme,
      );
    });

    testWidgets('uses the high-contrast colors when the system asks', (
      tester,
    ) async {
      expect(
        await schemeShown(tester, highContrast: true),
        appTheme(highContrast: true).colorScheme,
      );
    });

    testWidgets('and the dark high-contrast colors in dark mode', (
      tester,
    ) async {
      expect(
        await schemeShown(
          tester,
          highContrast: true,
          brightness: Brightness.dark,
        ),
        appTheme(brightness: Brightness.dark, highContrast: true).colorScheme,
      );
    });
  });
}
