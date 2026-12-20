import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';
import '../scan/scan_request.dart';
import 'app_theme.dart';
import 'focus_ring.dart';
import 'info_dialog.dart';

/// The identifier a `hashed` report would show for the made-up example file
/// (`privacyExamplePath` in the ARB files, one per language). Not a real scan:
/// the identifier only has the shape of the real one (16 hex characters), and
/// the real one changes with every scan.
const privacyExampleHashed = 'a3f19c7e02b58d64';

/// The levels in the order the choice lists them: the default first.
const privacyLevels = [Privacy.hashed, Privacy.aggregate, Privacy.plain];

/// The level's short name, as the choice shows it.
String levelName(AppLocalizations l10n, Privacy level) => switch (level) {
  Privacy.hashed => l10n.levelHashed,
  Privacy.aggregate => l10n.levelAggregate,
  Privacy.plain => l10n.levelPlain,
};

/// How the report treats names: three levels side by side, and under them
/// one line that shows what the report prints for a made-up file. The notes
/// open in a dialog from the info button.
class PrivacyChoice extends StatelessWidget {
  const PrivacyChoice({
    super.key,
    required this.privacy,
    required this.enabled,
    required this.onChanged,
  });

  final Privacy privacy;
  final bool enabled;
  final ValueChanged<Privacy> onChanged;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final note = theme.textTheme.bodySmall?.copyWith(
      color: colors.onSurfaceVariant,
    );
    final shown = switch (privacy) {
      Privacy.hashed => privacyExampleHashed,
      Privacy.aggregate => null,
      Privacy.plain => l10n.privacyExamplePath,
    };
    final hint = switch (privacy) {
      Privacy.hashed => l10n.levelHashedHint,
      Privacy.aggregate => l10n.levelAggregateHint,
      Privacy.plain => l10n.levelPlainHint,
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            FocusRing(
              child: SegmentedButton<Privacy>(
                key: const ValueKey('privacy-choice'),
                segments: [
                  for (final level in privacyLevels)
                    ButtonSegment(
                      value: level,
                      label: Text(
                        levelName(l10n, level),
                        key: ValueKey('privacy-${level.cliValue}'),
                      ),
                    ),
                ],
                selected: {privacy},
                showSelectedIcon: false,
                onSelectionChanged: enabled
                    ? (selection) => onChanged(selection.single)
                    : null,
              ),
            ),
            InfoButton(
              key: const ValueKey('about-names'),
              label: l10n.aboutNames,
              onPressed: () => showInfo(
                context,
                title: l10n.aboutNames,
                lines: _notes(l10n, privacy),
              ),
            ),
          ],
        ),
        const SizedBox(height: 8),
        // What the report prints for the made-up file at this level.
        Semantics(
          key: const ValueKey('privacy-current'),
          container: true,
          child: Text.rich(
            TextSpan(
              children: [
                TextSpan(text: hint),
                if (shown != null) ...[
                  const TextSpan(text: '\n'),
                  TextSpan(text: '${l10n.privacyExampleTitle}: '),
                  TextSpan(text: l10n.privacyExamplePath, style: monoStyle),
                  const TextSpan(text: '  →  '),
                  TextSpan(
                    text: shown,
                    style: monoStyle.copyWith(
                      color: colors.primary,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ],
              ],
            ),
            style: note,
          ),
        ),
      ],
    );
  }

  static List<String> _notes(AppLocalizations l10n, Privacy level) => [
    l10n.privacyContents,
    ...switch (level) {
      Privacy.hashed => [
        l10n.privacyHashedLead,
        l10n.privacyHashedLinkable,
        l10n.privacyHashedClear,
      ],
      Privacy.aggregate => [
        l10n.privacyAggregateLead,
        l10n.privacyAggregateClear,
      ],
      Privacy.plain => [l10n.privacyPlainLead, l10n.privacyPlainAuthors],
    },
    l10n.privacyNotSaved,
  ];
}
