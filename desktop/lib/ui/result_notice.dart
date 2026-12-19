import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';
import '../scan/report_summary.dart';
import '../scan/scanner_process.dart';
import 'app_theme.dart';
import 'failure_view.dart';

/// What the user should read before the summary: for a partial scan (exit 3)
/// the 「一部のファイルを分析できませんでした」 notice with its reasons and, when
/// the reason has a known fix, the way to retry; for a complete scan, a note
/// that leaving out binary and similar files is expected.
class ResultNotice extends StatelessWidget {
  const ResultNotice({
    super.key,
    required this.summary,
    required this.partial,
    required this.stderrTail,
    required this.onRetry,
  });

  final ReportSummary summary;
  final bool partial;
  final List<String> stderrTail;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    if (!partial) {
      if (summary.skipped.isEmpty) return const SizedBox.shrink();
      return Padding(
        padding: const EdgeInsets.only(bottom: 16),
        child: Text(l10n.completeExclusionsNote),
      );
    }
    final reasons = [
      if (summary.unreadableDirectories > 0)
        l10n.partialUnreadableDirectories(summary.unreadableDirectories),
      if (summary.incompleteFirstParty > 0)
        l10n.partialIncompleteFiles(summary.incompleteFirstParty),
    ];
    // Unreadable folders and files that failed to read are fixed by access
    // rights. Oversized files have no fix the app offers yet.
    final recoverable =
        summary.unreadableDirectories > 0 || (summary.failed['io'] ?? 0) > 0;
    final onCard = theme.colorScheme.onErrorContainer;
    return Padding(
      padding: const EdgeInsets.only(bottom: 16),
      child: Card(
        color: theme.colorScheme.errorContainer,
        child: Padding(
          padding: const EdgeInsets.all(16),
          // errorContainer is dark at high contrast, so everything on it is
          // onErrorContainer, as the color scheme pairs them; the retry
          // button and the focus ring too, as the scheme's primary.
          child: Theme(
            data: themeFromScheme(
              theme.colorScheme.copyWith(
                primary: onCard,
                onPrimary: theme.colorScheme.errorContainer,
              ),
            ),
            child: DefaultTextStyle.merge(
              style: TextStyle(color: onCard),
              child: ExpansionTileTheme(
                data: ExpansionTileThemeData(
                  textColor: onCard,
                  collapsedTextColor: onCard,
                  iconColor: onCard,
                  collapsedIconColor: onCard,
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Semantics(
                      header: true,
                      child: Text(
                        l10n.partialTitle,
                        style: theme.textTheme.titleMedium?.copyWith(
                          color: onCard,
                        ),
                      ),
                    ),
                    const SizedBox(height: 8),
                    Text(l10n.partialIntro),
                    for (final reason in reasons) Text(reason),
                    if (reasons.isEmpty) Text(l10n.partialUnknownReason),
                    if (recoverable) ...[
                      const SizedBox(height: 8),
                      Text(
                        '${l10n.failureNextStepLabel}: ${l10n.partialRecovery}',
                      ),
                      const SizedBox(height: 12),
                      FilledButton(
                        onPressed: onRetry,
                        child: Text(l10n.retryScan),
                      ),
                    ],
                    StderrDetails(
                      exitCode: partialCoverageExitCode,
                      stderrTail: stderrTail,
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
