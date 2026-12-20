import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';
import 'focus_ring.dart';

/// A small round "i" that opens a note. Its spoken name is what it explains.
class InfoButton extends StatelessWidget {
  const InfoButton({super.key, required this.label, required this.onPressed});

  final String label;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) => FocusRing(
    child: IconButton(
      tooltip: label,
      onPressed: onPressed,
      color: Theme.of(context).colorScheme.primary,
      icon: const Icon(Icons.info_outline),
    ),
  );
}

/// The longer notes the screen leaves out, one paragraph per line.
Future<void> showInfo(
  BuildContext context, {
  required String title,
  required List<String> lines,
}) => showDialog<void>(
  context: context,
  builder: (context) {
    final l10n = AppLocalizations.of(context);
    return AlertDialog(
      key: const ValueKey('info-dialog'),
      title: Text(title),
      content: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 520),
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (final (i, line) in lines.indexed) ...[
                if (i > 0) const SizedBox(height: 10),
                Text(line),
              ],
            ],
          ),
        ),
      ),
      actions: [
        FilledButton(
          autofocus: true,
          onPressed: () => Navigator.of(context).pop(),
          child: Text(l10n.closeDialog),
        ),
      ],
    );
  },
);
