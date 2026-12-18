import 'dart:io';

import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';
import '../scan/report_summary.dart';
import '../scan/scan_controller.dart';

/// Returns the folder the user picked, or null when they cancelled.
typedef FolderPicker = Future<String?> Function();

class ScanScreen extends StatelessWidget {
  const ScanScreen({
    super.key,
    required this.controller,
    required this.pickFolder,
  });

  final ScanController controller;
  final FolderPicker pickFolder;

  Future<void> _choose() async {
    final path = await pickFolder();
    if (path != null) controller.chooseFolder(Directory(path));
  }

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Scaffold(
      appBar: AppBar(title: Text(l10n.appTitle)),
      body: ListenableBuilder(
        listenable: controller,
        builder: (context, _) {
          final state = controller.state;
          final scanning = state is Scanning;
          final folder = switch (state) {
            Idle() => null,
            FolderChosen(:final folder) ||
            Scanning(:final folder) ||
            Succeeded(:final folder) ||
            Failed(:final folder) => folder,
          };
          return Padding(
            padding: const EdgeInsets.all(24),
            child: ListView(
              children: [
                Wrap(
                  spacing: 12,
                  runSpacing: 12,
                  children: [
                    OutlinedButton(
                      onPressed: scanning ? null : _choose,
                      child: Text(l10n.chooseFolder),
                    ),
                    FilledButton(
                      onPressed: folder == null || scanning
                          ? null
                          : controller.start,
                      child: Text(l10n.startScan),
                    ),
                  ],
                ),
                const SizedBox(height: 16),
                Text(
                  folder == null
                      ? l10n.noFolderSelected
                      : '${l10n.selectedFolder}: ${folder.path}',
                ),
                const SizedBox(height: 24),
                switch (state) {
                  Idle() || FolderChosen() => const SizedBox.shrink(),
                  Scanning() => Row(
                    children: [
                      const SizedBox.square(
                        dimension: 20,
                        child: CircularProgressIndicator(strokeWidth: 2),
                      ),
                      const SizedBox(width: 12),
                      Text(l10n.scanning),
                    ],
                  ),
                  Succeeded(:final summary) => _Result(summary: summary),
                  Failed() => Text(
                    l10n.scanFailed,
                    style: TextStyle(
                      color: Theme.of(context).colorScheme.error,
                    ),
                  ),
                },
                const SizedBox(height: 24),
                Text(l10n.localOnlyNotice),
              ],
            ),
          );
        },
      ),
    );
  }
}

class _Result extends StatelessWidget {
  const _Result({required this.summary});

  final ReportSummary summary;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final totals = summary.inventoryTotals;
    final rows = <(String, String)>[
      (l10n.collectorVersion, summary.collectorVersion),
      (l10n.schemaVersion, summary.schemaVersion),
      (l10n.privacyLevel, summary.privacy.cliValue),
      (l10n.filesTotal, '${summary.filesTotal}'),
      (l10n.inventoryFiles, '${totals.files}'),
      (l10n.inventoryCode, '${totals.code}'),
      (l10n.inventoryComments, '${totals.comments}'),
      (l10n.inventoryBlanks, '${totals.blanks}'),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Semantics(
          header: true,
          child: Text(
            l10n.scanResult,
            style: Theme.of(context).textTheme.titleLarge,
          ),
        ),
        const SizedBox(height: 8),
        for (final (label, value) in rows)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 2),
            child: Text('$label: $value', key: ValueKey('result:$label')),
          ),
      ],
    );
  }
}
