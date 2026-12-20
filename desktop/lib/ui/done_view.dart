import 'dart:io';

import 'package:flutter/material.dart';
import 'package:intl/intl.dart';
import 'package:path/path.dart' as p;

import '../l10n/app_localizations.dart';
import '../scan/report_summary.dart';
import '../scan/scanner_process.dart';
import '../scan/scan_request.dart';
import 'app_theme.dart';
import 'focus_ring.dart';
import 'privacy_choice.dart';
import 'result_notice.dart';
import 'result_view.dart';
import 'summary_view.dart';

/// A finished scan on one screen: three numbers, the main languages, and
/// what to do with the report. Everything else opens in the details dialog.
class DoneView extends StatefulWidget {
  const DoneView({
    super.key,
    required this.summary,
    required this.outDir,
    required this.partial,
    required this.stderrTail,
    required this.openLocation,
    required this.onRetry,
    required this.onNewScan,
  });

  final ReportSummary summary;
  final Directory outDir;
  final bool partial;
  final List<String> stderrTail;
  final LocationOpener openLocation;
  final VoidCallback onRetry;
  final VoidCallback onNewScan;

  @override
  State<DoneView> createState() => _DoneViewState();
}

class _DoneViewState extends State<DoneView> {
  bool _openFailed = false;

  Future<void> _open(String path) async {
    bool opened;
    try {
      opened = await widget.openLocation(Uri.file(path));
    } on Object {
      opened = false;
    }
    if (mounted) setState(() => _openFailed = !opened);
  }

  Future<void> _details() => showDialog<void>(
    context: context,
    builder: (context) => _DetailsDialog(
      summary: widget.summary,
      outDir: widget.outDir,
      partial: widget.partial,
      stderrTail: widget.stderrTail,
      openLocation: widget.openLocation,
      onRetry: () {
        Navigator.of(context).pop();
        widget.onRetry();
      },
    ),
  );

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final summary = widget.summary;
    final dir = widget.outDir.path;
    final number = NumberFormat.decimalPattern(l10n.localeName);
    return Column(
      key: const ValueKey('done-view'),
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Row(
          children: [
            Icon(
              widget.partial ? Icons.error_outline : Icons.check_circle,
              color: widget.partial ? colors.error : colors.primary,
              size: 32,
            ),
            const SizedBox(width: 12),
            Expanded(
              child: Semantics(
                header: true,
                liveRegion: true,
                child: Text(l10n.doneTitle, style: theme.textTheme.titleLarge),
              ),
            ),
            const SizedBox(width: 12),
            OutlinedButton.icon(
              key: const ValueKey('new-scan'),
              onPressed: widget.onNewScan,
              icon: const Icon(Icons.refresh),
              label: Text(l10n.newScan),
            ),
          ],
        ),
        if (widget.partial) ...[
          const SizedBox(height: 8),
          Text(
            l10n.partialShort,
            key: const ValueKey('partial-short'),
            style: TextStyle(color: colors.error),
          ),
        ],
        const SizedBox(height: 8),
        // The level the report really has (`meta.privacy`), so a plain
        // report is never sent without a reminder.
        Text(
          '${l10n.namesLabel}: ${levelName(l10n, summary.privacy)}',
          key: const ValueKey('done-privacy'),
          style: theme.textTheme.bodySmall?.copyWith(
            color: summary.privacy == Privacy.plain
                ? colors.error
                : colors.onSurfaceVariant,
            fontWeight: summary.privacy == Privacy.plain
                ? FontWeight.w700
                : null,
          ),
        ),
        const SizedBox(height: 28),
        Wrap(
          spacing: 48,
          runSpacing: 16,
          children: [
            _Stat(number.format(summary.filesTotal), l10n.statFiles),
            _Stat(number.format(summary.inventoryTotals.code), l10n.statLines),
            _Stat('${summary.languages.length}', l10n.statLanguages),
          ],
        ),
        if (summary.languages.isNotEmpty) ...[
          const SizedBox(height: 28),
          _LanguageBars(summary: summary),
        ],
        const SizedBox(height: 32),
        Wrap(
          spacing: 12,
          runSpacing: 12,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            FilledButton.icon(
              key: const ValueKey('open-report'),
              onPressed: () => _open(p.join(dir, reportHtmlFileName)),
              icon: const Icon(Icons.description_outlined),
              label: Text(l10n.openReport),
            ),
            OutlinedButton.icon(
              key: const ValueKey('open-folder'),
              onPressed: () => _open(dir),
              icon: const Icon(Icons.folder_open_outlined),
              label: Text(l10n.openFolder),
            ),
            TextButton(
              key: const ValueKey('show-details'),
              onPressed: _details,
              child: Text(l10n.showDetails),
            ),
          ],
        ),
        const SizedBox(height: 12),
        SelectableText(
          '${l10n.outputFolder}: $dir',
          style: monoStyle.copyWith(
            fontSize: 13,
            color: colors.onSurfaceVariant,
          ),
        ),
        if (_openFailed)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(l10n.openFailed, style: TextStyle(color: colors.error)),
          ),
      ],
    );
  }
}

class _Stat extends StatelessWidget {
  const _Stat(this.value, this.label);

  final String value;
  final String label;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Semantics(
      label: '$value $label',
      excludeSemantics: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            value,
            style: monoStyle.copyWith(
              fontSize: 32,
              fontWeight: FontWeight.w700,
              color: theme.colorScheme.onSurface,
              height: 1.2,
            ),
          ),
          Text(
            label,
            style: theme.textTheme.bodySmall?.copyWith(
              color: theme.colorScheme.onSurfaceVariant,
            ),
          ),
        ],
      ),
    );
  }
}

/// The languages with the most code, longest bar first. The rest are counted
/// on one line under them.
class _LanguageBars extends StatelessWidget {
  const _LanguageBars({required this.summary});

  static const _shown = 4;

  final ReportSummary summary;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final sorted = [...summary.languages]
      ..sort((a, b) => b.counts.code.compareTo(a.counts.code));
    final top = sorted.take(_shown).toList();
    final most = top.first.counts.code;
    final rest = sorted.length - top.length;
    return Column(
      key: const ValueKey('language-bars'),
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final row in top)
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Semantics(
              label: '${row.language}: ${l10n.linesShort(row.counts.code)}',
              excludeSemantics: true,
              child: Row(
                children: [
                  SizedBox(
                    width: MediaQuery.textScalerOf(context).scale(120),
                    child: Text(row.language),
                  ),
                  Expanded(
                    child: ClipRRect(
                      borderRadius: BorderRadius.circular(4),
                      child: LinearProgressIndicator(
                        value: most == 0 ? 0 : row.counts.code / most,
                        minHeight: 10,
                        color: colors.primary,
                        backgroundColor: colors.primaryContainer,
                      ),
                    ),
                  ),
                  const SizedBox(width: 12),
                  SizedBox(
                    width: MediaQuery.textScalerOf(context).scale(120),
                    child: Text(
                      l10n.linesShort(row.counts.code),
                      textAlign: TextAlign.end,
                      style: monoStyle.copyWith(fontSize: 13),
                    ),
                  ),
                ],
              ),
            ),
          ),
        if (rest > 0)
          Text(
            l10n.moreLanguages(rest),
            style: theme.textTheme.bodySmall?.copyWith(
              color: colors.onSurfaceVariant,
            ),
          ),
      ],
    );
  }
}

/// Everything the result screen leaves out: the partial-scan notice, the
/// full summary and the details for information security staff.
class _DetailsDialog extends StatelessWidget {
  const _DetailsDialog({
    required this.summary,
    required this.outDir,
    required this.partial,
    required this.stderrTail,
    required this.openLocation,
    required this.onRetry,
  });

  final ReportSummary summary;
  final Directory outDir;
  final bool partial;
  final List<String> stderrTail;
  final LocationOpener openLocation;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Dialog(
      key: const ValueKey('details-dialog'),
      insetPadding: const EdgeInsets.all(24),
      shape: const RoundedRectangleBorder(borderRadius: pageCorner),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(24, 12, 12, 12),
            child: Row(
              children: [
                Expanded(
                  child: Semantics(
                    header: true,
                    child: Text(
                      l10n.showDetails,
                      style: Theme.of(context).textTheme.titleLarge,
                    ),
                  ),
                ),
                FocusRing(
                  child: IconButton(
                    key: const ValueKey('close-details'),
                    tooltip: l10n.closeDialog,
                    onPressed: () => Navigator.of(context).pop(),
                    icon: const Icon(Icons.close),
                  ),
                ),
              ],
            ),
          ),
          const Divider(height: 1),
          Expanded(
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(24),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  ResultNotice(
                    summary: summary,
                    partial: partial,
                    stderrTail: stderrTail,
                    onRetry: onRetry,
                  ),
                  ResultView(
                    summary: summary,
                    outDir: outDir,
                    openLocation: openLocation,
                  ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}
