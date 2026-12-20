import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';

import '../app_language.dart';
import '../l10n/app_localizations.dart';
import 'app_theme.dart';
import 'focus_ring.dart';

/// The bar at the top of every screen: the app's name, the promise that the
/// scan stays on this computer, and the language switch.
/// The bar grows with the text, so the switch and its focus ring fit.
AppBar topBar(
  BuildContext context,
  String title,
  LanguageController language,
) => AppBar(
  titleSpacing: 0,
  toolbarHeight: math.max(
    48.0 + 2 * 8,
    MediaQuery.textScalerOf(context).scale(48) + 2 * 8,
  ),
  title: Builder(
    builder: (context) {
      final theme = Theme.of(context);
      final muted = theme.colorScheme.onSurfaceVariant;
      return Padding(
        padding: const EdgeInsets.only(left: 24, right: 12),
        child: Row(
          children: [
            Flexible(child: Text(title)),
            const SizedBox(width: 20),
            Expanded(
              child: Row(
                children: [
                  Icon(Icons.lock_outline, size: 16, color: muted),
                  const SizedBox(width: 6),
                  Flexible(
                    child: Text(
                      AppLocalizations.of(context).localOnlyNotice,
                      key: const ValueKey('local-only'),
                      style: theme.textTheme.bodySmall?.copyWith(color: muted),
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      );
    },
  ),
  actions: [
    LanguageSwitch(language: language),
    const SizedBox(width: 16),
  ],
);

/// 日本語 / English, always in the top bar. Each name is written in its own
/// language so it can be found from either one, and tells a screen reader
/// which language to speak it in.
class LanguageSwitch extends StatelessWidget {
  const LanguageSwitch({super.key, required this.language});

  final LanguageController language;

  @override
  Widget build(BuildContext context) {
    return Semantics(
      container: true,
      label: AppLocalizations.of(context).languageSwitchLabel,
      child: ValueListenableBuilder<AppLanguage>(
        valueListenable: language,
        builder: (context, current, _) => FocusRing(
          child: SegmentedButton<AppLanguage>(
            key: const ValueKey('language-switch'),
            style: SegmentedButton.styleFrom(
              textStyle: Theme.of(context).textTheme.bodySmall
                  ?.copyWith(fontWeight: FontWeight.w700),
              shape: const RoundedRectangleBorder(borderRadius: pageCorner),
            ),
            segments: [
              for (final option in AppLanguage.values)
                ButtonSegment(
                  value: option,
                  label: Semantics(
                    attributedLabel: AttributedString(
                      option.nativeName,
                      attributes: [
                        LocaleStringAttribute(
                          locale: option.locale,
                          range: TextRange(
                            start: 0,
                            end: option.nativeName.length,
                          ),
                        ),
                      ],
                    ),
                    excludeSemantics: true,
                    child: Text(option.nativeName),
                  ),
                ),
            ],
            selected: {current},
            showSelectedIcon: false,
            onSelectionChanged: (selection) =>
                language.select(selection.single),
          ),
        ),
      ),
    );
  }
}
