import 'dart:io';

import 'package:flutter/material.dart';
import 'package:url_launcher/url_launcher.dart';

import '../app_language.dart';
import '../l10n/app_localizations.dart';
import '../scan/dropped_items.dart';
import '../scan/preflight.dart';
import '../scan/scan_controller.dart';
import '../scan/scan_progress.dart';
import 'failure_view.dart';
import 'folder_drop_area.dart';
import 'language_switch.dart';
import 'result_notice.dart';
import 'result_view.dart';
import 'summary_view.dart';

/// Returns the folder the user picked, or null when they cancelled.
typedef FolderPicker = Future<String?> Function();

/// The identifier a `hashed` report would show for the made-up example file
/// (`privacyExamplePath` in the ARB files, one per language). Not a real scan:
/// the identifier only has the shape of the real one (16 hex characters), and
/// the real one changes with every scan.
const privacyExampleHashed = 'a3f19c7e02b58d64';

class ScanScreen extends StatelessWidget {
  const ScanScreen({
    super.key,
    required this.controller,
    required this.language,
    required this.pickFolder,
    FolderPicker? pickOutputFolder,
    this.openLocation = launchUrl,
  }) : pickOutputFolder = pickOutputFolder ?? pickFolder;

  final ScanController controller;
  final LanguageController language;
  final FolderPicker pickFolder;
  final FolderPicker pickOutputFolder;
  final LocationOpener openLocation;

  Future<void> _choose() async {
    final path = await pickFolder();
    if (path != null) controller.chooseFolder(Directory(path));
  }

  Future<void> _chooseOutput() async {
    final path = await pickOutputFolder();
    if (path != null) controller.chooseOutputRoot(Directory(path));
  }

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Scaffold(
      appBar: AppBar(
        title: Text(l10n.appTitle),
        actions: [LanguageSwitch(language: language)],
      ),
      body: FolderDropArea(
        onDropped: controller.chooseDropped,
        builder: (context, dragging) => ListenableBuilder(
          listenable: controller,
          builder: (context, _) {
            final state = controller.state;
            final scanning = state is Scanning || state is Cancelling;
            final folder = switch (state) {
              Idle() => null,
              FolderChosen(:final folder) ||
              Scanning(:final folder) ||
              Cancelling(:final folder) ||
              Cancelled(:final folder) ||
              Succeeded(:final folder) ||
              Refused(:final folder) ||
              Failed(:final folder) => folder,
            };
            return Column(
              children: [
                Expanded(
                  child: _Centered(
                    child: ListView(
                      padding: const EdgeInsets.all(24),
                      children: [
                        const _OfflineBanner(),
                        switch (state) {
                          Succeeded(
                            :final summary,
                            :final outDir,
                            :final partial,
                            :final stderrTail,
                          ) =>
                            Padding(
                              padding: const EdgeInsets.only(bottom: 24),
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  ResultNotice(
                                    summary: summary,
                                    partial: partial,
                                    stderrTail: stderrTail,
                                    onRetry: controller.start,
                                  ),
                                  ResultView(
                                    key: ValueKey(outDir.path),
                                    summary: summary,
                                    outDir: outDir,
                                    openLocation: openLocation,
                                  ),
                                ],
                              ),
                            ),
                          Failed(:final failure) => Padding(
                            padding: const EdgeInsets.only(bottom: 24),
                            child: FailureView(
                              failure: failure,
                              onRetry: controller.start,
                              onResetToDefaults: controller.resetToDefaults,
                            ),
                          ),
                          _ => const SizedBox.shrink(),
                        },
                        _Section(
                          heading: l10n.folderHeading,
                          child: _FolderStep(
                            folder: folder,
                            dragging: dragging,
                            refusal: controller.dropRefusal,
                            busy: scanning,
                            onChoose: _choose,
                          ),
                        ),
                        _Section(
                          heading: l10n.privacyHeading,
                          child: const _PrivacyStep(),
                        ),
                        _Section(
                          heading: l10n.outputHeading,
                          child: _OutputStep(
                            root: controller.outputRoot,
                            busy: scanning,
                            onChange: _chooseOutput,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
                Material(
                  elevation: 3,
                  child: _Centered(
                    child: Padding(
                      padding: const EdgeInsets.all(16),
                      child: SizedBox(
                        width: double.infinity,
                        child: _ActionBar(
                          state: state,
                          canStart: folder != null && !scanning,
                          onStart: controller.start,
                          onCancel: controller.cancel,
                          onChooseFolder: _choose,
                          onChooseOutput: _chooseOutput,
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            );
          },
        ),
      ),
    );
  }
}

class _Centered extends StatelessWidget {
  const _Centered({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Align(
    alignment: Alignment.topCenter,
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 880),
      child: child,
    ),
  );
}

/// Always in view: the start and cancel buttons, and what the scan is doing
/// or why it did not start.
class _ActionBar extends StatelessWidget {
  const _ActionBar({
    required this.state,
    required this.canStart,
    required this.onStart,
    required this.onCancel,
    required this.onChooseFolder,
    required this.onChooseOutput,
  });

  final ScanState state;
  final bool canStart;
  final VoidCallback onStart;
  final VoidCallback onCancel;
  final VoidCallback onChooseFolder;
  final VoidCallback onChooseOutput;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        switch (state) {
          Scanning(:final progress) => _Working(
            label: l10n.scanning,
            progress: progress,
          ),
          Cancelling() => _Working(label: l10n.cancelling),
          Cancelled() => Text(l10n.scanCancelled),
          Refused(:final problem) => _ProblemNotice(
            problem: problem,
            onChooseFolder: onChooseFolder,
            onChooseOutput: onChooseOutput,
          ),
          Idle() ||
          FolderChosen() ||
          Succeeded() ||
          Failed() => const SizedBox.shrink(),
        },
        if (state is Scanning ||
            state is Cancelling ||
            state is Cancelled ||
            state is Refused)
          const SizedBox(height: 12),
        Wrap(
          spacing: 12,
          runSpacing: 12,
          children: [
            FilledButton(
              onPressed: canStart ? onStart : null,
              child: Text(l10n.startScan),
            ),
            if (state is Scanning || state is Cancelling)
              OutlinedButton(
                onPressed: state is Scanning ? onCancel : null,
                child: Text(l10n.cancelScan),
              ),
          ],
        ),
      ],
    );
  }
}

/// Always at the top: the analysis stays on this computer.
class _OfflineBanner extends StatelessWidget {
  const _OfflineBanner();

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return Container(
      margin: const EdgeInsets.only(bottom: 24),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: colors.secondaryContainer,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Row(
        children: [
          Icon(Icons.lock_outline, color: colors.onSecondaryContainer),
          const SizedBox(width: 12),
          Expanded(
            child: Text(
              AppLocalizations.of(context).localOnlyNotice,
              style: TextStyle(color: colors.onSecondaryContainer),
            ),
          ),
        ],
      ),
    );
  }
}

class _Section extends StatelessWidget {
  const _Section({required this.heading, required this.child});

  final String heading;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(bottom: 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(heading, style: Theme.of(context).textTheme.titleMedium),
          const SizedBox(height: 8),
          child,
        ],
      ),
    );
  }
}

/// The drop zone, the picker button and the current selection.
class _FolderStep extends StatelessWidget {
  const _FolderStep({
    required this.folder,
    required this.dragging,
    required this.refusal,
    required this.busy,
    required this.onChoose,
  });

  final Directory? folder;
  final bool dragging;
  final DropRefusal? refusal;
  final bool busy;
  final VoidCallback onChoose;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final selected = folder;
    return AnimatedContainer(
      key: const ValueKey('drop-zone'),
      duration: const Duration(milliseconds: 120),
      width: double.infinity,
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: dragging ? colors.primaryContainer : null,
        border: Border.all(
          color: dragging ? colors.primary : colors.outlineVariant,
          width: dragging ? 2 : 1,
        ),
        borderRadius: BorderRadius.circular(12),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(dragging ? l10n.dropActive : l10n.dropHint),
          const SizedBox(height: 12),
          OutlinedButton(
            onPressed: busy ? null : onChoose,
            child: Text(l10n.chooseFolder),
          ),
          const SizedBox(height: 12),
          Text(
            selected == null
                ? l10n.noFolderSelected
                : '${l10n.selectedFolder}: ${selected.path}',
          ),
          if (selected != null) ...[
            const SizedBox(height: 4),
            Text(l10n.changeFolderHint, style: theme.textTheme.bodySmall),
          ],
          if (refusal case final refusal?) ...[
            const SizedBox(height: 12),
            Text(
              switch (refusal) {
                DropRefusal.notAFolder => l10n.dropRefusedNotAFolder,
                DropRefusal.severalItems => l10n.dropRefusedSeveral,
              },
              key: const ValueKey('drop-refused'),
              style: TextStyle(color: colors.error),
            ),
          ],
        ],
      ),
    );
  }
}

/// What the report holds and what `hashed` means, with a made-up example.
class _PrivacyStep extends StatelessWidget {
  const _PrivacyStep();

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(l10n.privacyContents),
        const SizedBox(height: 8),
        Text(l10n.privacyHashedLead),
        const SizedBox(height: 12),
        Container(
          width: double.infinity,
          padding: const EdgeInsets.all(12),
          decoration: BoxDecoration(
            color: theme.colorScheme.surfaceContainerHighest,
            borderRadius: BorderRadius.circular(8),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(l10n.privacyExampleTitle, style: theme.textTheme.labelLarge),
              const SizedBox(height: 8),
              Text(
                '${l10n.privacyExampleOriginal}: ${l10n.privacyExamplePath}',
              ),
              const SizedBox(height: 4),
              Text.rich(
                TextSpan(
                  text: '${l10n.privacyExampleReport}: ',
                  children: const [
                    TextSpan(
                      text: privacyExampleHashed,
                      style: TextStyle(fontFamily: 'monospace'),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

/// Where run folders go, what stays on disk, and that nothing leaves the
/// computer.
class _OutputStep extends StatelessWidget {
  const _OutputStep({
    required this.root,
    required this.busy,
    required this.onChange,
  });

  final Directory root;
  final bool busy;
  final VoidCallback onChange;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    // The system folder panel keeps a record of its own, outside the app.
    final osMemory = switch (Theme.of(context).platform) {
      TargetPlatform.macOS => l10n.osMemoryMac,
      TargetPlatform.windows => l10n.osMemoryWindows,
      _ => null,
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text('${l10n.outputLocation}: ${root.path}'),
        const SizedBox(height: 8),
        OutlinedButton(
          onPressed: busy ? null : onChange,
          child: Text(l10n.changeOutput),
        ),
        const SizedBox(height: 12),
        Text(l10n.outputNewFolder),
        const SizedBox(height: 8),
        Text(l10n.outputRemains),
        if (osMemory != null) ...[const SizedBox(height: 8), Text(osMemory)],
      ],
    );
  }
}

/// Why the scan did not start, with the one action that recovers.
class _ProblemNotice extends StatelessWidget {
  const _ProblemNotice({
    required this.problem,
    required this.onChooseFolder,
    required this.onChooseOutput,
  });

  final PreflightProblem problem;
  final VoidCallback onChooseFolder;
  final VoidCallback onChooseOutput;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final message = switch (problem) {
      PreflightProblem.inputMissing => l10n.problemInputMissing,
      PreflightProblem.inputNotFolder => l10n.problemInputNotFolder,
      PreflightProblem.inputUnreadable => l10n.problemInputUnreadable,
      PreflightProblem.outputInsideInput => l10n.problemOutputInsideInput,
      PreflightProblem.outputNotWritable => l10n.problemOutputNotWritable,
    };
    return Column(
      key: const ValueKey('preflight-problem'),
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          message,
          style: TextStyle(color: Theme.of(context).colorScheme.error),
        ),
        const SizedBox(height: 12),
        FilledButton.tonal(
          key: const ValueKey('problem-recovery'),
          onPressed: problem.fixesInput ? onChooseFolder : onChooseOutput,
          child: Text(
            problem.fixesInput ? l10n.chooseFolder : l10n.changeOutput,
          ),
        ),
      ],
    );
  }
}

/// An activity indicator that always spins, so a scan whose progress lines
/// stop still looks alive, plus the counts once a line has arrived.
class _Working extends StatelessWidget {
  const _Working({
    required this.label,
    this.progress = const ProgressUnknown(),
  });

  final String label;
  final ScanProgress progress;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            const SizedBox.square(
              dimension: 20,
              child: CircularProgressIndicator(strokeWidth: 2),
            ),
            const SizedBox(width: 12),
            Text(label),
            if (progress case ProgressCounted(:final done, :final total)) ...[
              const SizedBox(width: 12),
              Text(
                l10n.scanProgress(done, total),
                key: const ValueKey('scan-progress'),
              ),
            ],
          ],
        ),
        if (progress case ProgressCounted(:final done, :final total)) ...[
          const SizedBox(height: 8),
          LinearProgressIndicator(value: done / total),
        ],
      ],
    );
  }
}
