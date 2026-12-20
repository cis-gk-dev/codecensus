import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';

import '../app_language.dart';
import '../l10n/app_localizations.dart';
import 'app_theme.dart';
import 'focus_ring.dart';

/// The chapter band at the top of every screen: the title on the page's
/// measure, the language switch at its end.
AppBar bandAppBar(String title, LanguageController language) => AppBar(
  titleSpacing: 0,
  title: Align(
    alignment: Alignment.topCenter,
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: pageMeasure),
      child: Padding(
        padding: const EdgeInsets.only(left: 32, right: 16),
        child: Row(
          children: [
            Expanded(child: Text(title)),
            LanguageSwitch(language: language),
          ],
        ),
      ),
    ),
  ),
);

/// 日本語 / English, always in the app bar. Each name is written in its own
/// language so it can be found from either one, and tells a screen reader
/// which language to speak it in.
class LanguageSwitch extends StatelessWidget {
  const LanguageSwitch({super.key, required this.language});

  final LanguageController language;

  @override
  Widget build(BuildContext context) {
    // Printed in reverse on the blue band: white type and a white focus
    // ring, which the band's own blue would hide.
    final page = Theme.of(context).colorScheme;
    final band = page.copyWith(
      primary: page.onPrimary,
      onPrimary: page.primary,
      surface: page.primary,
      onSurface: page.onPrimary,
      outline: page.onPrimary,
      // The active language: a deeper ink with a check, so the white focus
      // ring never lands on white.
      secondaryContainer: Color.lerp(page.primary, Colors.black, 0.45),
      onSecondaryContainer: page.onPrimary,
    );
    return Theme(
      data: themeFromScheme(band)
          .copyWith(textTheme: Theme.of(context).textTheme),
      child: _switch(context),
    );
  }

  Widget _switch(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(right: 16),
      child: Semantics(
        container: true,
        label: AppLocalizations.of(context).languageSwitchLabel,
        child: ValueListenableBuilder<AppLanguage>(
          valueListenable: language,
          builder: (context, current, _) => FocusRing(
            child: SegmentedButton<AppLanguage>(
              key: const ValueKey('language-switch'),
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
              showSelectedIcon: true,
              onSelectionChanged: (selection) =>
                  language.select(selection.single),
            ),
          ),
        ),
      ),
    );
  }
}
