import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';

import '../app_language.dart';
import '../l10n/app_localizations.dart';
import 'focus_ring.dart';

/// 日本語 / English, always in the app bar. Each name is written in its own
/// language so it can be found from either one, and tells a screen reader
/// which language to speak it in.
class LanguageSwitch extends StatelessWidget {
  const LanguageSwitch({super.key, required this.language});

  final LanguageController language;

  @override
  Widget build(BuildContext context) {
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
              showSelectedIcon: false,
              onSelectionChanged: (selection) =>
                  language.select(selection.single),
            ),
          ),
        ),
      ),
    );
  }
}
