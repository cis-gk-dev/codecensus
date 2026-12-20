import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';
import '../scan/scan_failure.dart';
import 'failure_responses.dart';
import 'focus_ring.dart';

/// The screen for a scan with no result: what happened, the next step and its
/// buttons. The scanner's raw stderr sits behind a collapsed 詳細 control and
/// is never shown until the user opens it.
class FailureView extends StatelessWidget {
  const FailureView({
    super.key,
    required this.failure,
    required this.onRetry,
    required this.onResetToDefaults,
    this.onBack,
  });

  final ScanFailure failure;
  final VoidCallback onRetry;
  final VoidCallback onResetToDefaults;

  /// Back to the setup, with the same folder.
  final VoidCallback? onBack;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final response = failureResponse(failure.kind);
    return Column(
      key: const ValueKey('failure-view'),
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Icon(Icons.error_outline, size: 32, color: theme.colorScheme.error),
        const SizedBox(height: 12),
        Semantics(
          header: true,
          liveRegion: true,
          child: Text(
            response.message(l10n),
            style: theme.textTheme.titleMedium?.copyWith(
              color: theme.colorScheme.error,
            ),
          ),
        ),
        const SizedBox(height: 8),
        Text(response.nextStep(l10n)),
        if (response.actions.isNotEmpty || onBack != null) ...[
          const SizedBox(height: 20),
          Wrap(
            spacing: 12,
            runSpacing: 12,
            children: [
              for (final action in response.actions)
                switch (action) {
                  RecoveryAction.retry => FilledButton(
                    onPressed: onRetry,
                    child: Text(l10n.retryScan),
                  ),
                  RecoveryAction.resetToDefaults => FilledButton(
                    onPressed: onResetToDefaults,
                    child: Text(l10n.resetSettings),
                  ),
                },
              if (onBack case final onBack?)
                OutlinedButton(
                  key: const ValueKey('failure-back'),
                  onPressed: onBack,
                  child: Text(l10n.backToSetup),
                ),
            ],
          ),
        ],
        StderrDetails(
          exitCode: failure.exitCode,
          stderrTail: failure.stderrTail,
        ),
      ],
    );
  }
}

/// A collapsed 詳細 disclosure with the exit code and the stderr tail.
/// Nothing when the scanner gave neither.
class StderrDetails extends StatelessWidget {
  const StderrDetails({
    super.key,
    required this.exitCode,
    required this.stderrTail,
  });

  final int? exitCode;
  final List<String> stderrTail;

  @override
  Widget build(BuildContext context) {
    if (exitCode == null && stderrTail.isEmpty) return const SizedBox.shrink();
    final l10n = AppLocalizations.of(context);
    return Padding(
      padding: const EdgeInsets.only(top: 8),
      child: FocusRing(
        inset: true,
        child: ExpansionTile(
          key: const ValueKey('failure-details'),
          title: Text(l10n.failureDetails),
          // Clear of the focus ring drawn inside the tile.
          tilePadding: const EdgeInsets.symmetric(horizontal: 12),
          childrenPadding: const EdgeInsets.only(bottom: 8),
          expandedCrossAxisAlignment: CrossAxisAlignment.start,
          expandedAlignment: Alignment.centerLeft,
          children: [
            Text(
              l10n.failureDetailsNote,
              style: Theme.of(context).textTheme.bodySmall,
            ),
            const SizedBox(height: 8),
            SelectableText(
              [
                if (exitCode != null) l10n.failureExitCode(exitCode!),
                ...stderrTail,
              ].join('\n'),
              style: const TextStyle(fontFamily: 'monospace'),
            ),
          ],
        ),
      ),
    );
  }
}
