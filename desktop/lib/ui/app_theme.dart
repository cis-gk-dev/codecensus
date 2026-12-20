import 'package:flutter/material.dart';

import 'focus_ring.dart';

/// The manual's two inks: sumi for text and rules, one spot blue for the
/// shell and every action.
const spotBlue = Color(0xFF0058A3);
const sumi = Color(0xFF1A1A1A);

/// The marker under the part of a path the report replaces.
const markerAmber = Color(0xFFF2A900);

/// Paths, hashes and counts: tabular monospace figures.
const monoStyle = TextStyle(
  fontFamily: 'Menlo',
  fontFamilyFallback: [
    'Consolas',
    'Hiragino Sans',
    'Yu Gothic UI',
    'Meiryo',
    'monospace',
  ],
  fontFeatures: [FontFeature.tabularFigures()],
);

/// The width of the screen's one column.
const pageMeasure = 680.0;

/// Every corner on the screen.
const pageCorner = BorderRadius.all(Radius.circular(8));

/// The app's colors. [highContrast] is for a system that asks for it
/// (macOS "Increase contrast", the Windows high-contrast themes): the
/// scheme's highest contrast level, and borders as dark as the text, so
/// the edges of the drop zone, the tables and the banners are as easy to see
/// as the words. Every button draws the focus ring while it has the keyboard
/// focus.
ThemeData appTheme({
  Brightness brightness = Brightness.light,
  bool highContrast = false,
}) {
  var scheme = ColorScheme.fromSeed(
    seedColor: spotBlue,
    brightness: brightness,
    contrastLevel: highContrast ? 1.0 : 0.0,
  );
  if (highContrast) {
    scheme = scheme.copyWith(outlineVariant: scheme.onSurface);
  } else if (brightness == Brightness.light) {
    // White paper printed in sumi and the spot blue.
    scheme = scheme.copyWith(
      primary: spotBlue,
      onPrimary: Colors.white,
      primaryContainer: const Color(0xFFE8F0F8),
      onPrimaryContainer: const Color(0xFF00325E),
      surface: Colors.white,
      onSurface: sumi,
      onSurfaceVariant: const Color(0xFF4A4A4A),
      surfaceContainerHighest: const Color(0xFFF1F3F5),
      outline: const Color(0xFF6B6B6B),
      outlineVariant: const Color(0xFFC9CDD2),
    );
  }
  return themeFromScheme(scheme);
}

/// The app's theme for [scheme]. A colored card passes its own scheme, whose
/// primary contrasts with the card, so the focus ring on it stays visible.
ThemeData themeFromScheme(ColorScheme scheme) {
  // Two sizes carry the page: 15 for reading, 13 for notes. Rank is weight.
  final base = ThemeData(colorScheme: scheme, useMaterial3: true).textTheme;
  final text = base.copyWith(
    titleLarge: base.titleLarge?.copyWith(
      fontSize: 24,
      fontWeight: FontWeight.w700,
      letterSpacing: 0.5,
    ),
    titleMedium: base.titleMedium?.copyWith(
      fontSize: 15,
      fontWeight: FontWeight.w700,
      height: 1.6,
    ),
    titleSmall: base.titleSmall?.copyWith(
      fontSize: 15,
      fontWeight: FontWeight.w700,
      height: 1.6,
    ),
    bodyLarge: base.bodyLarge?.copyWith(fontSize: 15, height: 1.7),
    bodyMedium: base.bodyMedium?.copyWith(fontSize: 15, height: 1.7),
    bodySmall: base.bodySmall?.copyWith(fontSize: 13, height: 1.6),
    labelLarge: base.labelLarge?.copyWith(
      fontSize: 13,
      fontWeight: FontWeight.w700,
    ),
  );
  const corner = RoundedRectangleBorder(borderRadius: pageCorner);
  final ringed = ButtonStyle(
    shape: WidgetStateProperty.resolveWith(
      (states) => states.contains(WidgetState.focused)
          ? FocusRingBorder(inner: corner, color: scheme.primary)
          : corner,
    ),
    minimumSize: const WidgetStatePropertyAll(Size(64, 48)),
    padding: const WidgetStatePropertyAll(
      EdgeInsets.symmetric(horizontal: 20, vertical: 10),
    ),
    textStyle: WidgetStatePropertyAll(text.labelLarge?.copyWith(fontSize: 15)),
  );
  final outlined = ringed.copyWith(
    side: WidgetStateProperty.resolveWith(
      (states) => BorderSide(
        color: states.contains(WidgetState.disabled)
            ? scheme.onSurface.withValues(alpha: 0.38)
            : scheme.primary,
      ),
    ),
  );
  return ThemeData(
    colorScheme: scheme,
    useMaterial3: true,
    textTheme: text,
    scaffoldBackgroundColor: scheme.surface,
    dividerTheme: DividerThemeData(color: scheme.onSurface, thickness: 1),
    filledButtonTheme: FilledButtonThemeData(style: ringed),
    outlinedButtonTheme: OutlinedButtonThemeData(style: outlined),
    textButtonTheme: TextButtonThemeData(style: ringed),
    // A segment is drawn 48 px high, the size of its target, so the
    // [FocusRing] round the focused segment hugs what the eye sees.
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: SegmentedButton.styleFrom(
        visualDensity: const VisualDensity(vertical: 2),
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        shape: corner,
      ),
    ),
    // The top bar: the page's own white, a hairline under it. Room for the
    // language switch and its focus ring.
    appBarTheme: AppBarTheme(
      toolbarHeight: 48 + 2 * 8,
      backgroundColor: scheme.surface,
      foregroundColor: scheme.onSurface,
      surfaceTintColor: Colors.transparent,
      scrolledUnderElevation: 0,
      elevation: 0,
      centerTitle: false,
      shape: Border(bottom: BorderSide(color: scheme.outlineVariant)),
      titleTextStyle: text.titleMedium?.copyWith(
        color: scheme.onSurface,
        fontSize: 17,
      ),
    ),
    // The stock focused border is 2 px, and its outer pixel only turns from
    // the outline color to primary, which is hard to see. One more than the
    // ring's width leaves a ring's width of change against the background.
    inputDecorationTheme: InputDecorationThemeData(
      focusedBorder: OutlineInputBorder(
        borderSide: BorderSide(color: scheme.primary, width: ringWidth + 1),
      ),
    ),
  );
}
