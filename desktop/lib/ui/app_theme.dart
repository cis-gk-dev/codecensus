import 'package:flutter/material.dart';

import 'focus_ring.dart';

const _seed = Colors.indigo;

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
    seedColor: _seed,
    brightness: brightness,
    contrastLevel: highContrast ? 1.0 : 0.0,
  );
  if (highContrast) {
    scheme = scheme.copyWith(outlineVariant: scheme.onSurface);
  }
  return themeFromScheme(scheme);
}

/// The app's theme for [scheme]. A colored card passes its own scheme, whose
/// primary contrasts with the card, so the focus ring on it stays visible.
ThemeData themeFromScheme(ColorScheme scheme) {
  // Material 3 buttons are stadiums; null keeps the stock shape unfocused.
  final ringed = ButtonStyle(
    shape: WidgetStateProperty.resolveWith(
      (states) => states.contains(WidgetState.focused)
          ? FocusRingBorder(inner: const StadiumBorder(), color: scheme.primary)
          : null,
    ),
  );
  return ThemeData(
    colorScheme: scheme,
    useMaterial3: true,
    filledButtonTheme: FilledButtonThemeData(style: ringed),
    outlinedButtonTheme: OutlinedButtonThemeData(style: ringed),
    textButtonTheme: TextButtonThemeData(style: ringed),
    // A segment is drawn 48 px high, the size of its target, so the
    // [FocusRing] round the focused segment hugs what the eye sees.
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: SegmentedButton.styleFrom(
        visualDensity: const VisualDensity(vertical: 2),
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
    ),
    // Room for the language switch and its focus ring.
    appBarTheme: const AppBarTheme(toolbarHeight: 48 + 2 * 8),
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
