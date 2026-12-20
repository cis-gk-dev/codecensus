import 'package:flutter/material.dart';

import '../app_language.dart';
import '../l10n/app_localizations.dart';
import 'app_theme.dart';
import 'language_switch.dart';

/// Shown instead of the scan screen when the bundled scanner is missing, does
/// not run, or is not the version this app was built with.
class MissingScannerScreen extends StatelessWidget {
  const MissingScannerScreen({super.key, required this.language});

  final LanguageController language;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    return Scaffold(
      appBar: topBar(context, l10n.appTitle, language),
      body: SingleChildScrollView(
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: pageMeasure),
            child: Padding(
              padding: const EdgeInsets.fromLTRB(32, 48, 32, 32),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Icon(
                    Icons.error_outline,
                    size: 32,
                    color: theme.colorScheme.error,
                  ),
                  const SizedBox(height: 12),
                  Semantics(
                    header: true,
                    child: Text(
                      l10n.scannerUnavailableTitle,
                      style: theme.textTheme.titleMedium,
                    ),
                  ),
                  const SizedBox(height: 8),
                  Text(l10n.scannerUnavailableBody),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
