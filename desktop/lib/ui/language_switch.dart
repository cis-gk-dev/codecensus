import 'package:flutter/material.dart';

import '../app_language.dart';

/// 日本語 / English, always in the app bar. Each name is written in its own
/// language so it can be found from either one.
class LanguageSwitch extends StatelessWidget {
  const LanguageSwitch({super.key, required this.language});

  final LanguageController language;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(right: 16),
      child: ValueListenableBuilder<AppLanguage>(
        valueListenable: language,
        builder: (context, current, _) => SegmentedButton<AppLanguage>(
          key: const ValueKey('language-switch'),
          segments: [
            for (final option in AppLanguage.values)
              ButtonSegment(value: option, label: Text(option.nativeName)),
          ],
          selected: {current},
          showSelectedIcon: false,
          style: const ButtonStyle(
            visualDensity: VisualDensity.compact,
            tapTargetSize: MaterialTapTargetSize.shrinkWrap,
          ),
          onSelectionChanged: (selection) => language.select(selection.single),
        ),
      ),
    );
  }
}
