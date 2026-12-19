import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:url_launcher/url_launcher.dart';

import '../app_language.dart';
import '../l10n/app_localizations.dart';
import '../scan/dropped_items.dart';
import '../scan/preflight.dart';
import '../scan/scan_controller.dart';
import '../scan/scan_progress.dart';
import '../scan/scan_request.dart';
import 'failure_view.dart';
import 'focus_ring.dart';
import 'folder_drop_area.dart';
import 'language_switch.dart';
import 'plain_confirmation.dart';
import 'privacy_step.dart';
import 'result_notice.dart';
import 'result_view.dart';
import 'summary_view.dart';

export 'privacy_step.dart' show privacyExampleHashed;

/// Returns the folder the user picked, or null when they cancelled.
typedef FolderPicker = Future<String?> Function();

class ScanScreen extends StatefulWidget {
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

  @override
  State<ScanScreen> createState() => _ScanScreenState();
}

class _ScanScreenState extends State<ScanScreen> {
  final _scroll = ScrollController();

  /// Where a finished scan shows what happened, and the summary's heading.
  final _result = GlobalKey();
  final _resultHeading = GlobalKey();

  ScanController get controller => widget.controller;
  LanguageController get language => widget.language;
  FolderPicker get pickFolder => widget.pickFolder;
  FolderPicker get pickOutputFolder => widget.pickOutputFolder;
  LocationOpener get openLocation => widget.openLocation;

  @override
  void initState() {
    super.initState();
    FocusManager.instance.addListener(_revealFocus);
  }

  @override
  void dispose() {
    FocusManager.instance.removeListener(_revealFocus);
    _scroll.dispose();
    super.dispose();
  }

  /// Scrolls the focused control fully into view, whichever side of the view
  /// it is on. Tab traversal only scrolls toward the direction of travel, so
  /// when the order wraps round through the app bar or the start bar, the
  /// control it lands on can be above (or, going back, below) the view.
  /// The focus ring round it is revealed too, clear of the start bar's
  /// shadow; a control taller than the view shows from its top.
  void _revealFocus() {
    final context = FocusManager.instance.primaryFocus?.context;
    if (context == null || !context.mounted || !_scroll.hasClients) return;
    if (Scrollable.maybeOf(context)?.position != _scroll.position) return;
    // A text field's focus is on its text; the field is the box round it.
    var drawn = context;
    context.visitAncestorElements((e) {
      if (e.widget is! InputDecorator) return true;
      drawn = e;
      return false;
    });
    final box = drawn.findRenderObject();
    if (box is! RenderBox || !box.attached || !box.hasSize) return;
    final viewport = RenderAbstractViewport.maybeOf(box);
    if (viewport == null) return;
    final rect = (Offset.zero & box.size).inflate(ringGap + ringWidth + 8);
    final atTop = viewport.getOffsetToReveal(box, 0, rect: rect).offset;
    final atBottom = viewport.getOffsetToReveal(box, 1, rect: rect).offset;
    final position = _scroll.position;
    final target = atBottom > atTop || position.pixels > atTop
        ? atTop
        : math.max(position.pixels, atBottom);
    final clamped = target.clamp(
      position.minScrollExtent,
      position.maxScrollExtent,
    );
    if (clamped != position.pixels) position.jumpTo(clamped);
  }

  Future<void> _choose() async {
    final path = await pickFolder();
    if (path != null) controller.chooseFolder(Directory(path));
  }

  /// Every way to start a scan comes here, so a `plain` scan always asks
  /// first, the retry buttons included. Cancelling the question starts
  /// nothing and puts the level back to `hashed`.
  Future<void> _start(BuildContext context) async {
    final plain = controller.privacy == Privacy.plain;
    if (plain && !await confirmPlainScan(context)) {
      controller.choosePrivacy(Privacy.hashed);
      return;
    }
    await controller.start(plainConfirmed: plain);
    // The person may have scrolled down to the start button. Once the result,
    // or the reason there is none, is laid out, bring its top to the top of
    // the view, and then the summary's heading into view if it is below, at
    // large text. Without motion.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      for (final (key, policy) in [
        (_result, ScrollPositionAlignmentPolicy.explicit),
        (_resultHeading, ScrollPositionAlignmentPolicy.keepVisibleAtEnd),
      ]) {
        final context = key.currentContext;
        if (context != null) {
          Scrollable.ensureVisible(context, alignmentPolicy: policy);
        }
      }
    });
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
      // Tab follows the page from top to bottom: the result, the folder, the
      // privacy choice, the output, then the start button in the bar below.
      // The default reading order groups controls by height, and the long
      // tables of the details view overlap the bar, so it jumps between them.
      body: FocusTraversalGroup(
        policy: OrderedTraversalPolicy(),
        child: FolderDropArea(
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
                      // Built whole, not lazily: a control scrolled out of
                      // a lazy list is disposed and drops out of the Tab
                      // order. The long tables virtualize their own rows.
                      child: SingleChildScrollView(
                        controller: _scroll,
                        padding: const EdgeInsets.all(24),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            const _OfflineBanner(),
                            _Order(
                              0,
                              KeyedSubtree(
                                key: _result,
                                child: switch (state) {
                                  Succeeded(
                                    :final summary,
                                    :final outDir,
                                    :final partial,
                                    :final stderrTail,
                                  ) =>
                                    Padding(
                                      padding: const EdgeInsets.only(
                                        bottom: 24,
                                      ),
                                      child: Column(
                                        crossAxisAlignment:
                                            CrossAxisAlignment.start,
                                        children: [
                                          ResultNotice(
                                            summary: summary,
                                            partial: partial,
                                            stderrTail: stderrTail,
                                            onRetry: () => _start(context),
                                          ),
                                          ResultView(
                                            key: ValueKey(outDir.path),
                                            // A partial result's notice is its
                                            // first heading, at the top.
                                            headingKey: partial
                                                ? null
                                                : _resultHeading,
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
                                      onRetry: () => _start(context),
                                      onResetToDefaults:
                                          controller.resetToDefaults,
                                    ),
                                  ),
                                  _ => const SizedBox.shrink(),
                                },
                              ),
                            ),
                            _Order(
                              1,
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
                            ),
                            _Order(
                              2,
                              _Section(
                                heading: l10n.privacyHeading,
                                child: PrivacyStep(
                                  privacy: controller.privacy,
                                  enabled: !scanning,
                                  onChanged: controller.choosePrivacy,
                                ),
                              ),
                            ),
                            _Order(
                              3,
                              _Section(
                                heading: l10n.outputHeading,
                                child: _OutputStep(
                                  root: controller.outputRoot,
                                  busy: scanning,
                                  onChange: _chooseOutput,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                  _Order(
                    4,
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
                              onStart: () => _start(context),
                              onCancel: controller.cancel,
                              onChooseFolder: _choose,
                              onChooseOutput: _chooseOutput,
                            ),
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
      ),
    );
  }
}

/// Where [child] comes in the Tab order of the screen, the lowest first.
class _Order extends StatelessWidget {
  const _Order(this.position, this.child);

  final double position;
  final Widget child;

  @override
  Widget build(BuildContext context) =>
      FocusTraversalOrder(order: NumericFocusOrder(position), child: child);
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
          Cancelled() => Semantics(
            liveRegion: true,
            child: Text(l10n.scanCancelled),
          ),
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
          Semantics(
            header: true,
            child: Text(
              heading,
              style: Theme.of(context).textTheme.titleMedium,
            ),
          ),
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
      // primaryContainer is dark at high contrast, so while it shows, the
      // text on it is onPrimaryContainer.
      child: DefaultTextStyle.merge(
        style: dragging ? TextStyle(color: colors.onPrimaryContainer) : null,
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
              Semantics(
                liveRegion: true,
                child: Text(
                  switch (refusal) {
                    DropRefusal.notAFolder => l10n.dropRefusedNotAFolder,
                    DropRefusal.severalItems => l10n.dropRefusedSeveral,
                  },
                  key: const ValueKey('drop-refused'),
                  style: TextStyle(color: colors.error),
                ),
              ),
            ],
          ],
        ),
      ),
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
        Semantics(
          liveRegion: true,
          child: Text(
            message,
            style: TextStyle(color: Theme.of(context).colorScheme.error),
          ),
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
    final counted = switch (progress) {
      ProgressCounted(:final done, :final total) => l10n.scanProgress(
        done,
        total,
      ),
      _ => null,
    };
    // Only the label is a live region. The count changes many times a
    // second, so it is left to be read on demand, and the bar carries it as
    // its value.
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Wrap(
          spacing: 12,
          runSpacing: 4,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            const ExcludeSemantics(
              child: SizedBox.square(
                dimension: 20,
                child: CircularProgressIndicator(strokeWidth: 2),
              ),
            ),
            Semantics(liveRegion: true, child: Text(label)),
            if (counted != null)
              Text(counted, key: const ValueKey('scan-progress')),
          ],
        ),
        if (progress case ProgressCounted(:final done, :final total)) ...[
          const SizedBox(height: 8),
          ExcludeSemantics(child: LinearProgressIndicator(value: done / total)),
        ],
      ],
    );
  }
}
