import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';

/// Asks before a `plain` scan, every time. True only when the user presses
/// the confirm button; cancel, Escape and a click outside all answer false.
/// Nothing here remembers the answer.
Future<bool> confirmPlainScan(BuildContext context) async {
  final confirmed = await showDialog<bool>(
    context: context,
    builder: (context) {
      final l10n = AppLocalizations.of(context);
      return AlertDialog(
        key: const ValueKey('plain-confirmation'),
        title: Text(l10n.plainConfirmTitle),
        content: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(l10n.plainConfirmBody),
              const SizedBox(height: 12),
              Text(l10n.plainConfirmAsk),
            ],
          ),
        ),
        actions: [
          // Cancel has the focus, so pressing Enter right away does not
          // confirm.
          OutlinedButton(
            autofocus: true,
            onPressed: () => Navigator.of(context).pop(false),
            child: Text(l10n.plainConfirmCancel),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: Text(l10n.plainConfirmOk),
          ),
        ],
      );
    },
  );
  return confirmed ?? false;
}
