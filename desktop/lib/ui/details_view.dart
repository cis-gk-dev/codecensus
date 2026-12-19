import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:path/path.dart' as p;

import '../l10n/app_localizations.dart';
import '../scan/details_worker.dart';
import '../scan/report_details.dart';
import '../scan/scan_request.dart';
import '../scan/scanner_process.dart';
import 'summary_view.dart';

/// Starts the worker for a report. Tests replace it.
typedef DetailsStarter = Future<DetailsWorker> Function(String reportJsonPath);

/// The scan as a reviewer for information security wants it: the settings and
/// privacy level, searchable tables of what the report lists, and secret
/// counts. Every value is the report's own. The view derives no score,
/// verdict or percentage.
class DetailsView extends StatefulWidget {
  const DetailsView({
    super.key,
    required this.outDir,
    required this.openLocation,
    this.start = DetailsWorker.start,
  });

  final Directory outDir;
  final LocationOpener openLocation;
  final DetailsStarter start;

  @override
  State<DetailsView> createState() => _DetailsViewState();
}

class _DetailsViewState extends State<DetailsView> {
  late final Future<DetailsWorker> _worker = widget.start(
    p.join(widget.outDir.path, reportJsonFileName),
  );

  @override
  void dispose() {
    _worker.then((w) => w.dispose(), onError: (Object _) {});
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return FutureBuilder<DetailsWorker>(
      future: _worker,
      builder: (context, snapshot) {
        if (snapshot.hasError) {
          return Text(
            l10n.detailsLoadFailed,
            key: const ValueKey('details-failed'),
            style: TextStyle(color: Theme.of(context).colorScheme.error),
          );
        }
        final worker = snapshot.data;
        if (worker == null) {
          return Row(
            key: const ValueKey('details-loading'),
            children: [
              const SizedBox.square(
                dimension: 20,
                child: CircularProgressIndicator(strokeWidth: 2),
              ),
              const SizedBox(width: 12),
              Text(l10n.detailsLoading),
            ],
          );
        }
        return _DetailsBody(
          worker: worker,
          outDir: widget.outDir,
          openLocation: widget.openLocation,
        );
      },
    );
  }
}

class _DetailsBody extends StatelessWidget {
  const _DetailsBody({
    required this.worker,
    required this.outDir,
    required this.openLocation,
  });

  final DetailsWorker worker;
  final Directory outDir;
  final LocationOpener openLocation;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final d = worker.details;
    final privacy = d.meta.privacy;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(l10n.detailsTitle, large: true),
        const SizedBox(height: 4),
        Text(l10n.detailsIntro),
        const SizedBox(height: 16),
        _MetaSection(meta: d.meta),
        const SizedBox(height: 24),
        _SearchableTable<CoverageRow>(
          tableKey: 'coverage',
          title: l10n.coverageTableTitle,
          notes: [l10n.coverageTableNote],
          privacy: privacy,
          worker: worker,
          table: DetailsTable.coverage,
          rows: d.coverage.rows,
          emptyExplanation: privacy == Privacy.aggregate
              ? l10n.coverageAggregateExplanation(d.coverage.filesTotal)
              : l10n.coverageEmpty,
          columns: [
            _Column(l10n.columnIdentifier, 360, (r) => r.id),
            _Column(l10n.columnStatus, 120, (r) => r.status),
            _Column(l10n.columnReason, 120, (r) => r.reason),
            _Column(
              l10n.columnSyntaxErrors,
              100,
              (r) => r.syntaxErrors ? l10n.syntaxErrorsYes : null,
            ),
          ],
        ),
        const SizedBox(height: 24),
        _SearchableTable<DependencyRow>(
          tableKey: 'dependencies',
          title: l10n.dependenciesTableTitle,
          notes: [
            l10n.dependenciesTableNote,
            if (privacy == Privacy.hashed) l10n.dependenciesIdentifierNote,
            if (privacy == Privacy.aggregate)
              l10n.dependenciesAggregateExplanation,
          ],
          header: _VisibilityCounts(counts: d.dependencies.byVisibility),
          privacy: privacy,
          worker: worker,
          table: DetailsTable.dependencies,
          rows: d.dependencies.rows,
          emptyExplanation: l10n.dependenciesEmpty,
          columns: [
            _Column(
              l10n.columnLibrary,
              340,
              (r) => r.name ?? r.id ?? l10n.valueNotInReport,
            ),
            _Column(l10n.columnRole, 130, (r) => r.role),
            _Column(l10n.columnScope, 130, (r) => r.scope),
            _Column(l10n.columnVersion, 170, (r) => _version(l10n, r.version)),
            _Column(l10n.columnVersionStatus, 130, (r) => r.version.status),
            _Column(l10n.columnBuildSystem, 130, (r) => r.buildSystem),
            _Column(l10n.columnManifest, 220, (r) => r.manifest),
          ],
        ),
        const SizedBox(height: 24),
        _SearchableTable<RuntimeRow>(
          tableKey: 'runtimes',
          title: l10n.runtimesTableTitle,
          notes: [
            l10n.runtimesTableNote,
            if (privacy == Privacy.aggregate) l10n.runtimesAggregateExplanation,
          ],
          privacy: privacy,
          worker: worker,
          table: DetailsTable.runtimes,
          rows: d.runtimes,
          emptyExplanation: l10n.runtimesEmpty,
          columns: [
            _Column(l10n.columnPlatform, 130, (r) => r.platform),
            _Column(l10n.columnKind, 200, (r) => r.kind),
            _Column(l10n.columnVersion, 130, (r) => r.version),
            _Column(l10n.columnManifest, 260, (r) => r.manifest),
          ],
        ),
        const SizedBox(height: 24),
        _SearchableTable<TouchpointRow>(
          tableKey: 'touchpoints',
          title: l10n.touchpointsTableTitle,
          notes: [l10n.touchpointsTableNote],
          privacy: privacy,
          worker: worker,
          table: DetailsTable.touchpoints,
          rows: d.touchpoints,
          emptyExplanation: l10n.touchpointsEmpty,
          columns: [
            _Column(l10n.columnCategory, 160, (r) => r.category),
            _Column(l10n.columnName, 260, (r) => r.name),
            _Column(l10n.columnFiles, 110, (r) => r.files?.toString()),
            _Column(l10n.columnEvidence, 120, (r) => '${r.count}'),
          ],
        ),
        const SizedBox(height: 24),
        _SecretsSection(secrets: d.secrets),
        const SizedBox(height: 24),
        _Heading(l10n.limitsTitle),
        const SizedBox(height: 4),
        Text(l10n.limitsBody),
        const SizedBox(height: 24),
        _Heading(l10n.otherSectionsTitle),
        const SizedBox(height: 4),
        Text(l10n.otherSectionsBody),
        const SizedBox(height: 8),
        _OpenHtmlReport(outDir: outDir, openLocation: openLocation),
      ],
    );
  }
}

/// A version as the declaration states it: the value, the bounds of a range,
/// or nothing when none could be read.
String? _version(AppLocalizations l10n, DeclaredVersion v) {
  if (v.value != null) return v.value;
  final (min, max) = (v.min, v.max);
  if (min != null && max != null) {
    final range = l10n.versionRange(min, max);
    return v.maxInclusive ? '$range${l10n.versionMaxInclusive}' : range;
  }
  if (min != null) return l10n.versionRangeOpen(min);
  if (max != null) return l10n.versionRangeMaxOnly(max);
  return null;
}

class _Heading extends StatelessWidget {
  const _Heading(this.text, {this.large = false});

  final String text;
  final bool large;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context).textTheme;
    return Semantics(
      header: true,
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

String _privacyDescription(AppLocalizations l10n, Privacy privacy) =>
    switch (privacy) {
      Privacy.aggregate => l10n.privacyAggregateDescription,
      Privacy.hashed => l10n.privacyHashedDescription,
      Privacy.plain => l10n.privacyPlainDescription,
    };

class _MetaSection extends StatelessWidget {
  const _MetaSection({required this.meta});

  final DetailsMeta meta;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final scheme = Theme.of(context).colorScheme;
    final rows = <(String, String)>[
      (l10n.collectorVersion, meta.collectorVersion),
      (l10n.schemaVersion, meta.schemaVersion),
      (l10n.metaScanTime, meta.generatedAt),
      (l10n.metaHost, meta.hostOsFamily),
      (l10n.metaDuration, l10n.durationMs(meta.durationMs)),
    ];
    final settings = <(String, String)>[
      (l10n.metaRootCount, '${meta.rootCount}'),
      (l10n.metaMaxFileSize, l10n.byteCount(meta.maxFileSizeBytes)),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(l10n.metaTitle),
        const SizedBox(height: 8),
        DecoratedBox(
          key: const ValueKey('privacy-banner'),
          decoration: BoxDecoration(
            color: scheme.secondaryContainer,
            borderRadius: BorderRadius.circular(8),
          ),
          child: Padding(
            padding: const EdgeInsets.all(12),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  '${l10n.privacyLevel}: ${meta.privacy.cliValue}',
                  style: Theme.of(context).textTheme.titleSmall,
                ),
                Text(_privacyDescription(l10n, meta.privacy)),
              ],
            ),
          ),
        ),
        const SizedBox(height: 8),
        for (final (label, value) in rows) Text('$label: $value'),
        const SizedBox(height: 8),
        Text(l10n.metaSettings, style: Theme.of(context).textTheme.titleSmall),
        for (final (label, value) in settings) Text('$label: $value'),
      ],
    );
  }
}

class _VisibilityCounts extends StatelessWidget {
  const _VisibilityCounts({required this.counts});

  final Map<String, int> counts;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    String label(String key) => switch (key) {
      'public' => l10n.visibilityPublic,
      'declared_in_scan' => l10n.visibilityDeclaredInScan,
      'not_public' => l10n.visibilityNotPublic,
      _ => key,
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          l10n.dependenciesVisibilityTitle,
          style: Theme.of(context).textTheme.titleSmall,
        ),
        for (final MapEntry(:key, :value) in counts.entries)
          Text(
            '${label(key)}: ${l10n.tableRowCount(value)}',
            key: ValueKey('visibility:$key'),
          ),
      ],
    );
  }
}

class _SecretsSection extends StatelessWidget {
  const _SecretsSection({required this.secrets});

  final SecretCounts secrets;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(l10n.secretsTitle),
        const SizedBox(height: 4),
        _Note(l10n.secretsNote),
        const SizedBox(height: 8),
        Text(
          '${l10n.secretsFilesScanned}: '
          '${l10n.tableRowCount(secrets.filesScanned)}',
        ),
        Text(
          '${l10n.secretsFilesWith}: '
          '${l10n.tableRowCount(secrets.filesWithSecrets)}',
        ),
        Text(
          '${l10n.secretsTotal}: ${l10n.tableRowCount(secrets.total)}',
          key: const ValueKey('secrets-total'),
        ),
        if (secrets.kinds.isEmpty)
          Text(l10n.secretsNone)
        else
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: DataTable(
              columns: [
                DataColumn(label: Text(l10n.columnSecretKind)),
                DataColumn(label: Text(l10n.columnFiles), numeric: true),
                DataColumn(label: Text(l10n.columnOccurrences), numeric: true),
              ],
              rows: [
                for (final k in secrets.kinds)
                  DataRow(
                    cells: [
                      DataCell(Text(k.kind)),
                      DataCell(Text('${k.files}')),
                      DataCell(Text('${k.occurrences}')),
                    ],
                  ),
              ],
            ),
          ),
      ],
    );
  }
}

class _OpenHtmlReport extends StatefulWidget {
  const _OpenHtmlReport({required this.outDir, required this.openLocation});

  final Directory outDir;
  final LocationOpener openLocation;

  @override
  State<_OpenHtmlReport> createState() => _OpenHtmlReportState();
}

class _OpenHtmlReportState extends State<_OpenHtmlReport> {
  bool _failed = false;

  Future<void> _open() async {
    bool opened;
    try {
      opened = await widget.openLocation(
        Uri.file(p.join(widget.outDir.path, reportHtmlFileName)),
      );
    } on Object {
      opened = false;
    }
    if (mounted) setState(() => _failed = !opened);
  }

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        OutlinedButton(
          key: const ValueKey('details-open-report'),
          onPressed: _open,
          child: Text(l10n.openReport),
        ),
        if (_failed)
          Text(
            l10n.openFailed,
            style: TextStyle(color: Theme.of(context).colorScheme.error),
          ),
      ],
    );
  }
}

/// One column of a table: its header, width and the text of a row's cell. A
/// null cell shows a dash.
class _Column<T> {
  const _Column(this.header, this.width, this.cell);

  final String header;
  final double width;
  final String? Function(T row) cell;
}

const _rowHeight = 32.0;
const _tableHeight = 320.0;

/// A table of report rows that stays responsive at any size: only the rows in
/// view are built, and a search runs in the worker, which sends back the
/// indices of the matching rows. When [rows] is empty the table shows
/// [emptyExplanation] instead of an empty grid.
class _SearchableTable<T extends DetailsRow> extends StatefulWidget {
  const _SearchableTable({
    required this.tableKey,
    required this.title,
    required this.notes,
    required this.privacy,
    required this.worker,
    required this.table,
    required this.rows,
    required this.columns,
    required this.emptyExplanation,
    this.header,
  });

  final String tableKey;
  final String title;
  final List<String> notes;
  final Privacy privacy;
  final DetailsWorker worker;
  final DetailsTable table;
  final List<T> rows;
  final List<_Column<T>> columns;
  final String emptyExplanation;
  final Widget? header;

  @override
  State<_SearchableTable<T>> createState() => _SearchableTableState<T>();
}

class _SearchableTableState<T extends DetailsRow>
    extends State<_SearchableTable<T>> {
  final _vertical = ScrollController();
  final _horizontal = ScrollController();

  /// Indices of the rows that match the search, or null while it is empty.
  Int32List? _matches;
  var _search = 0;

  @override
  void dispose() {
    _vertical.dispose();
    _horizontal.dispose();
    super.dispose();
  }

  void _onQuery(String query) {
    final id = ++_search;
    if (query.trim().isEmpty) {
      setState(() => _matches = null);
      return;
    }
    widget.worker.filter(widget.table, query).then((matches) {
      if (mounted && id == _search) setState(() => _matches = matches);
    });
  }

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final rows = widget.rows;
    final matches = _matches;
    final shown = matches?.length ?? rows.length;
    return Column(
      key: ValueKey('table:${widget.tableKey}'),
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Heading(widget.title),
        const SizedBox(height: 4),
        Text(
          '${l10n.privacyLevel}: ${widget.privacy.cliValue}',
          key: ValueKey('table-privacy:${widget.tableKey}'),
          style: Theme.of(context).textTheme.labelMedium,
        ),
        for (final note in widget.notes) _Note(note),
        if (widget.header != null) ...[
          const SizedBox(height: 8),
          widget.header!,
        ],
        const SizedBox(height: 8),
        if (rows.isEmpty)
          Text(
            widget.emptyExplanation,
            key: ValueKey('table-empty:${widget.tableKey}'),
          )
        else ...[
          Row(
            children: [
              SizedBox(
                width: 320,
                child: TextField(
                  key: ValueKey('search:${widget.tableKey}'),
                  decoration: InputDecoration(
                    isDense: true,
                    prefixIcon: const Icon(Icons.search),
                    hintText: l10n.tableSearchHint,
                    border: const OutlineInputBorder(),
                  ),
                  onChanged: _onQuery,
                ),
              ),
              const SizedBox(width: 12),
              Text(
                matches == null
                    ? l10n.tableRowCount(rows.length)
                    : l10n.tableRowsShown(shown, rows.length),
                key: ValueKey('table-count:${widget.tableKey}'),
              ),
            ],
          ),
          const SizedBox(height: 8),
          SizedBox(height: _tableHeight, child: _grid(l10n, matches)),
        ],
      ],
    );
  }

  Widget _grid(AppLocalizations l10n, Int32List? matches) {
    final columns = widget.columns;
    final minWidth = columns.fold<double>(0, (sum, c) => sum + c.width);
    final scheme = Theme.of(context).colorScheme;
    Widget cells(
      String? Function(_Column<T> column) text, {
      bool bold = false,
    }) => Row(
      children: [
        for (final c in columns)
          SizedBox(
            width: c.width,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 8),
              child: Text(
                text(c) ?? l10n.tableEmptyCell,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: bold
                    ? const TextStyle(fontWeight: FontWeight.bold)
                    : null,
              ),
            ),
          ),
      ],
    );
    final count = matches?.length ?? widget.rows.length;
    return DecoratedBox(
      decoration: BoxDecoration(
        border: Border.all(color: scheme.outlineVariant),
        borderRadius: BorderRadius.circular(4),
      ),
      child: LayoutBuilder(
        builder: (context, constraints) => Scrollbar(
          controller: _horizontal,
          child: SingleChildScrollView(
            controller: _horizontal,
            scrollDirection: Axis.horizontal,
            child: SizedBox(
              width: constraints.maxWidth > minWidth
                  ? constraints.maxWidth
                  : minWidth,
              child: Column(
                children: [
                  SizedBox(
                    height: _rowHeight,
                    child: ColoredBox(
                      color: scheme.surfaceContainerHighest,
                      child: Align(
                        alignment: Alignment.centerLeft,
                        child: cells((c) => c.header, bold: true),
                      ),
                    ),
                  ),
                  Expanded(
                    child: count == 0
                        ? Center(child: Text(l10n.tableNoMatch))
                        : Scrollbar(
                            controller: _vertical,
                            child: ListView.builder(
                              controller: _vertical,
                              itemExtent: _rowHeight,
                              itemCount: count,
                              itemBuilder: (context, i) {
                                final row = widget
                                    .rows[matches == null ? i : matches[i]];
                                return Align(
                                  alignment: Alignment.centerLeft,
                                  child: cells((c) => c.cell(row)),
                                );
                              },
                            ),
                          ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
