import 'dart:io';

import 'package:flutter/material.dart';
import 'package:path/path.dart' as p;

import '../l10n/app_localizations.dart';
import '../scan/report_summary.dart';
import '../scan/scanner_process.dart';
import 'omission_reasons.dart';

/// Opens a file or folder with the operating system. True when it opened.
typedef LocationOpener = Future<bool> Function(Uri location);

/// The scan result in plain language: counts and reasons exactly as the
/// report states them. It shows no percentage and no score.
class SummaryView extends StatelessWidget {
  const SummaryView({
    super.key,
    required this.summary,
    required this.outDir,
    required this.openLocation,
    this.headingKey,
  });

  final ReportSummary summary;
  final Directory outDir;
  final LocationOpener openLocation;

  /// On the 分析結果 heading, for the screen to scroll it into view.
  final Key? headingKey;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(key: headingKey, l10n.scanResult, large: true, announce: true),
        const SizedBox(height: 8),
        _CoverageSection(summary: summary),
        const SizedBox(height: 24),
        _LanguagesSection(summary: summary),
        const SizedBox(height: 24),
        _OmissionsSection(summary: summary),
        const SizedBox(height: 24),
        _NextSteps(outDir: outDir, openLocation: openLocation),
        const SizedBox(height: 24),
        _Versions(summary: summary),
      ],
    );
  }
}

class _Heading extends StatelessWidget {
  const _Heading(
    this.text, {
    super.key,
    this.large = false,
    this.announce = false,
  });

  final String text;
  final bool large;

  /// A screen reader says the heading when it appears: for the one that
  /// tells a finished scan from the screen it replaced.
  final bool announce;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context).textTheme;
    return Semantics(
      header: true,
      liveRegion: announce,
      child: Text(text, style: large ? theme.titleLarge : theme.titleMedium),
    );
  }
}

class _Note extends StatelessWidget {
  const _Note(this.text);

  final String text;

  @override
  Widget build(BuildContext context) => Text(
    text,
    style: Theme.of(context).textTheme.bodySmall
        ?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant),
  );
}

class _CoverageSection extends StatelessWidget {
  const _CoverageSection({required this.summary});

  final ReportSummary summary;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final rows = <(String, int)>[
      (l10n.filesTotal, summary.filesTotal),
      (l10n.analysisParsed, summary.parsed),
      (l10n.analysisCountedOnly, summary.countedOnly),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(l10n.analysisSectionTitle),
        const SizedBox(height: 4),
        for (final (label, count) in rows)
          Text('$label: ${l10n.fileCount(count)}', key: ValueKey('cov:$label')),
        const SizedBox(height: 4),
        _Note(l10n.analysisCountedOnlyNote),
      ],
    );
  }
}

class _LanguagesSection extends StatelessWidget {
  const _LanguagesSection({required this.summary});

  final ReportSummary summary;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final total = summary.inventoryTotals;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(l10n.languagesSectionTitle),
        const SizedBox(height: 8),
        _Heading(l10n.firstPartyTitle),
        _Note(l10n.firstPartyNote),
        const SizedBox(height: 8),
        Text(
          l10n.linesOfCode(summary.linesOfCode.code),
          key: const ValueKey('linesOfCode'),
          style: Theme.of(context).textTheme.titleMedium,
        ),
        _Note(
          summary.linesOfCodeIsProgrammingOnly
              ? l10n.linesOfCodeNote
              : l10n.linesOfCodeLegacyNote,
        ),
        const SizedBox(height: 8),
        if (summary.languages.isEmpty)
          Text(l10n.noLanguages)
        else
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: DataTable(
              headingRowHeight: MediaQuery.textScalerOf(context).scale(56),
              dataRowMinHeight: MediaQuery.textScalerOf(context).scale(48),
              dataRowMaxHeight: double.infinity,
              columns: [
                DataColumn(label: Text(l10n.columnLanguage)),
                for (final label in [
                  l10n.columnFiles,
                  l10n.columnCode,
                  l10n.columnComments,
                  l10n.columnBlanks,
                ])
                  DataColumn(label: Text(label), numeric: true),
              ],
              rows: [
                for (final row in summary.languages)
                  _row(row.language, row.counts),
                _row(l10n.totalRow, total, bold: true),
              ],
            ),
          ),
        const SizedBox(height: 16),
        _Bucket(
          title: l10n.generatedTitle,
          note: l10n.generatedNote,
          counts: summary.generated,
          keyName: 'generated',
        ),
        const SizedBox(height: 16),
        _Bucket(
          title: l10n.vendoredTitle,
          note: l10n.vendoredNote,
          counts: summary.vendored,
          keyName: 'vendored',
        ),
      ],
    );
  }

  DataRow _row(String name, InventoryTotals c, {bool bold = false}) {
    Widget cell(String text) => Text(
      text,
      style: bold ? const TextStyle(fontWeight: FontWeight.bold) : null,
    );
    return DataRow(
      cells: [
        DataCell(cell(name)),
        DataCell(cell('${c.files}')),
        DataCell(cell('${c.code}')),
        DataCell(cell('${c.comments}')),
        DataCell(cell('${c.blanks}')),
      ],
    );
  }
}

/// Generated and vendored files carry no per-language split in the report's
/// bucket totals, so each is one line of counts.
class _Bucket extends StatelessWidget {
  const _Bucket({
    required this.title,
    required this.note,
    required this.counts,
    required this.keyName,
  });

  final String title;
  final String note;
  final InventoryTotals counts;
  final String keyName;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(title),
        _Note(note),
        Text(
          '${l10n.columnFiles}: ${counts.files}'
          ' / ${l10n.columnCode}: ${counts.code}'
          ' / ${l10n.columnComments}: ${counts.comments}'
          ' / ${l10n.columnBlanks}: ${counts.blanks}',
          key: ValueKey('bucket:$keyName'),
        ),
      ],
    );
  }
}

class _OmissionsSection extends StatelessWidget {
  const _OmissionsSection({required this.summary});

  final ReportSummary summary;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final none =
        summary.skipped.isEmpty &&
        summary.failed.isEmpty &&
        summary.unreadableDirectories == 0;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(l10n.omissionsSectionTitle),
        const SizedBox(height: 4),
        if (none) Text(l10n.noOmissions),
        if (summary.skipped.isNotEmpty)
          _ReasonGroup(
            title: l10n.skippedGroupTitle,
            kind: OmissionKind.skipped,
            counts: summary.skipped,
          ),
        if (summary.failed.isNotEmpty)
          _ReasonGroup(
            title: l10n.failedGroupTitle,
            kind: OmissionKind.failed,
            counts: summary.failed,
          ),
        if (summary.unreadableDirectories > 0)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  '${l10n.unreadableDirectories}: '
                  '${l10n.folderCount(summary.unreadableDirectories)}',
                ),
                _Note(l10n.unreadableDirectoriesNote),
              ],
            ),
          ),
      ],
    );
  }
}

class _ReasonGroup extends StatelessWidget {
  const _ReasonGroup({
    required this.title,
    required this.kind,
    required this.counts,
  });

  final String title;
  final OmissionKind kind;
  final Map<String, int> counts;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(title, style: Theme.of(context).textTheme.titleSmall),
          for (final MapEntry(:key, :value) in counts.entries)
            _reason(context, explainReason(l10n, kind, key), key, value),
        ],
      ),
    );
  }

  Widget _reason(BuildContext context, ReasonText text, String key, int n) {
    final l10n = AppLocalizations.of(context);
    return Padding(
      padding: const EdgeInsets.only(top: 6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        key: ValueKey('reason:${kind.name}:$key'),
        children: [
          Text('${text.label}: ${l10n.fileCount(n)}'),
          _Note(text.explanation),
        ],
      ),
    );
  }
}

class _NextSteps extends StatefulWidget {
  const _NextSteps({required this.outDir, required this.openLocation});

  final Directory outDir;
  final LocationOpener openLocation;

  @override
  State<_NextSteps> createState() => _NextStepsState();
}

class _NextStepsState extends State<_NextSteps> {
  bool _failed = false;

  Future<void> _open(String path) async {
    bool opened;
    try {
      opened = await widget.openLocation(Uri.file(path));
    } on Object {
      opened = false;
    }
    if (mounted) setState(() => _failed = !opened);
  }

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final dir = widget.outDir.path;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(l10n.nextStepsTitle),
        const SizedBox(height: 8),
        Wrap(
          spacing: 12,
          runSpacing: 12,
          children: [
            FilledButton(
              onPressed: () => _open(p.join(dir, reportHtmlFileName)),
              child: Text(l10n.openReport),
            ),
            OutlinedButton(
              onPressed: () => _open(dir),
              child: Text(l10n.openFolder),
            ),
          ],
        ),
        const SizedBox(height: 8),
        SelectableText('${l10n.outputFolder}: $dir'),
        if (_failed)
          Text(
            l10n.openFailed,
            style: TextStyle(color: Theme.of(context).colorScheme.error),
          ),
        const SizedBox(height: 8),
        Text(l10n.sharingNotice),
      ],
    );
  }
}

class _Versions extends StatelessWidget {
  const _Versions({required this.summary});

  final ReportSummary summary;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final rows = <(String, String)>[
      (l10n.collectorVersion, summary.collectorVersion),
      (l10n.schemaVersion, summary.schemaVersion),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [for (final (label, value) in rows) _Note('$label: $value')],
    );
  }
}
