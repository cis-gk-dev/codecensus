import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';

/// Shown instead of the scan screen when the bundled scanner is missing, does
/// not run, or is not the version this app was built with.
class MissingScannerScreen extends StatelessWidget {
  const MissingScannerScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Scaffold(
      appBar: AppBar(title: Text(l10n.appTitle)),
      body: Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Semantics(
              header: true,
              child: Text(
                l10n.scannerUnavailableTitle,
                style: Theme.of(context).textTheme.titleLarge,
              ),
            ),
            const SizedBox(height: 12),
            Text(l10n.scannerUnavailableBody),
          ],
        ),
      ),
    );
  }
}
