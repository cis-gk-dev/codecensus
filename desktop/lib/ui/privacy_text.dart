import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';
import '../scan/scan_request.dart';

/// The level's name as the screens show it, with the CLI value.
String privacyName(AppLocalizations l10n, Privacy privacy) => switch (privacy) {
  Privacy.aggregate => l10n.privacyNameAggregate,
  Privacy.hashed => l10n.privacyNameHashed,
  Privacy.plain => l10n.privacyNamePlain,
};

/// What a report at this level holds, in one or two sentences.
String privacyDescription(AppLocalizations l10n, Privacy privacy) =>
    switch (privacy) {
      Privacy.aggregate => l10n.privacyAggregateDescription,
      Privacy.hashed => l10n.privacyHashedDescription,
      Privacy.plain => l10n.privacyPlainDescription,
    };

/// The privacy level of a finished report, visible above its summary and
/// details. [privacy] comes from the report's own `meta.privacy`.
class PrivacyBanner extends StatelessWidget {
  const PrivacyBanner({super.key, required this.privacy});

  final Privacy privacy;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final scheme = Theme.of(context).colorScheme;
    final plain = privacy == Privacy.plain;
    final background = plain
        ? scheme.tertiaryContainer
        : scheme.secondaryContainer;
    final foreground = plain
        ? scheme.onTertiaryContainer
        : scheme.onSecondaryContainer;
    return DecoratedBox(
      key: const ValueKey('result-privacy-banner'),
      decoration: BoxDecoration(
        color: background,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: SizedBox(
          width: double.infinity,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                '${l10n.privacyLevel}: ${privacy.cliValue}',
                style: Theme.of(context).textTheme.titleSmall
                    ?.copyWith(color: foreground),
              ),
              Text(
                privacyDescription(l10n, privacy),
                style: TextStyle(color: foreground),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
