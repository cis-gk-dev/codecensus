import 'package:flutter/material.dart';

const _seed = Colors.indigo;

/// The app's colors. [highContrast] is for a system that asks for it
/// (macOS "Increase contrast", the Windows high-contrast themes): the
/// scheme's highest contrast level, and borders as dark as the text, so
/// the edges of the drop zone, the tables and the banners are as easy to see
/// as the words.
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
  return ThemeData(colorScheme: scheme, useMaterial3: true);
}
