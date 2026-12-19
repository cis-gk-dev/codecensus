import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';
import '../scan/scan_request.dart';
import 'focus_ring.dart';
import 'privacy_text.dart';

/// The identifier a `hashed` report would show for the made-up example file
/// (`privacyExamplePath` in the ARB files, one per language). Not a real scan:
/// the identifier only has the shape of the real one (16 hex characters), and
/// the real one changes with every scan.
const privacyExampleHashed = 'a3f19c7e02b58d64';

/// The levels in the order the choice lists them: the default first.
const _levelOrder = [Privacy.hashed, Privacy.aggregate, Privacy.plain];

/// What the report holds at the selected level, with a made-up example, and
/// the choice of level under collapsed advanced settings. The explanation is
/// always in view, so the selected level is never hidden by the collapse.
class PrivacyStep extends StatelessWidget {
  const PrivacyStep({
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
    final paragraphs = switch (privacy) {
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
    };
    final exampleReport = switch (privacy) {
      Privacy.hashed => Text.rich(
        TextSpan(
          text: '${l10n.privacyExampleReport}: ',
          children: const [
            TextSpan(
              text: privacyExampleHashed,
              style: TextStyle(fontFamily: 'monospace'),
            ),
          ],
        ),
      ),
      Privacy.aggregate => Text(
        '${l10n.privacyExampleReport}: ${l10n.privacyExampleAggregate}',
      ),
      Privacy.plain => Text(
        '${l10n.privacyExampleReport}: ${l10n.privacyExamplePath}',
      ),
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(l10n.privacyContents),
        const SizedBox(height: 12),
        Text(
          l10n.privacyCurrent(privacyName(l10n, privacy)),
          key: const ValueKey('privacy-current'),
          style: theme.textTheme.titleSmall,
        ),
        for (final paragraph in paragraphs) ...[
          const SizedBox(height: 8),
          Text(paragraph),
        ],
        const SizedBox(height: 12),
        Container(
          width: double.infinity,
          padding: const EdgeInsets.all(12),
          decoration: BoxDecoration(
            color: theme.colorScheme.surfaceContainerHighest,
            borderRadius: BorderRadius.circular(8),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(l10n.privacyExampleTitle, style: theme.textTheme.labelLarge),
              const SizedBox(height: 8),
              Text(
                '${l10n.privacyExampleOriginal}: ${l10n.privacyExamplePath}',
              ),
              const SizedBox(height: 4),
              exampleReport,
            ],
          ),
        ),
        const SizedBox(height: 12),
        FocusRing(
          inset: true,
          child: ExpansionTile(
            key: const ValueKey('advanced-settings'),
            title: Text(l10n.advancedSettingsTitle),
            subtitle: Text(l10n.advancedSettingsSubtitle),
            initiallyExpanded: false,
            // Clear of the focus ring drawn inside the tile.
            tilePadding: const EdgeInsets.symmetric(horizontal: 12),
            expandedAlignment: Alignment.centerLeft,
            children: [
              RadioGroup<Privacy>(
                groupValue: privacy,
                onChanged: (level) {
                  if (enabled && level != null) onChanged(level);
                },
                child: Column(
                  children: [
                    for (final level in _levelOrder)
                      RadioListTile<Privacy>(
                        key: ValueKey('privacy-${level.cliValue}'),
                        value: level,
                        enabled: enabled,
                        contentPadding: const EdgeInsets.symmetric(
                          horizontal: 12,
                        ),
                        title: Text(privacyName(l10n, level)),
                        subtitle: Text(switch (level) {
                          Privacy.aggregate => l10n.privacyOptionAggregate,
                          Privacy.hashed => l10n.privacyOptionHashed,
                          Privacy.plain => l10n.privacyOptionPlain,
                        }),
                      ),
                  ],
                ),
              ),
              Align(
                alignment: Alignment.centerLeft,
                child: Text(l10n.privacyNotSaved),
              ),
              const SizedBox(height: 8),
            ],
          ),
        ),
      ],
    );
  }
}
