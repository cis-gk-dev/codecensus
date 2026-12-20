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
import 'app_theme.dart';
import 'failure_view.dart';
import 'focus_ring.dart';
import 'folder_drop_area.dart';
import 'language_switch.dart';
import 'page_disclosure.dart';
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

  /// The choose-folder button, kept as one element when the drop target
  /// folds into the answer field, so the keyboard focus stays on it.
  final _chooseButton = GlobalKey();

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
  /// The focus ring round it is revealed too; a control taller than the view
  /// shows from its top.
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
    // The person has scrolled down to the start button. Once the result,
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
      // The band's title, switch and notice all sit on the page's measure.
      appBar: bandAppBar(l10n.appTitle, language),
      // Tab follows the page from top to bottom: the result, then the three
      // steps, the start button closing the last. The default reading order
      // groups controls by height, and the long tables of the details view
      // sit beside other controls, so it jumps between them.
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
              // Built whole, not lazily: a control scrolled out of a lazy
              // list is disposed and drops out of the Tab order. The long
              // tables virtualize their own rows.
              return SingleChildScrollView(
                controller: _scroll,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    const _OfflineBanner(),
                    _Centered(
                      child: Padding(
                        padding: const EdgeInsets.fromLTRB(32, 4, 32, 32),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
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
                                        top: 24,
                                        bottom: 16,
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
                                    padding: const EdgeInsets.only(
                                      top: 24,
                                      bottom: 16,
                                    ),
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
                              _Step(
                                number: 1,
                                first: true,
                                done: folder != null,
                                heading: l10n.folderHeading,
                                child: _FolderStep(
                                  buttonKey: _chooseButton,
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
                              _Step(
                                number: 2,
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
                              _Step(
                                number: 3,
                                heading: l10n.outputHeading,
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.start,
                                  children: [
                                    _OutputStep(
                                      root: controller.outputRoot,
                                      busy: scanning,
                                      onChange: _chooseOutput,
                                    ),
                                    const SizedBox(height: 24),
                                    _ActionBar(
                                      state: state,
                                      canStart: folder != null && !scanning,
                                      onStart: () => _start(context),
                                      onCancel: controller.cancel,
                                      onChooseFolder: _choose,
                                      onChooseOutput: _chooseOutput,
                                    ),
                                  ],
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ],
                ),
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
      constraints: const BoxConstraints(maxWidth: pageMeasure),
      child: child,
    ),
  );
}

/// The close of step 3: the start and cancel buttons, and what the scan is
/// doing or why it did not start. Cancel stands well apart from start.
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
          const SizedBox(height: 16),
        Wrap(
          spacing: 40,
          runSpacing: 16,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            FilledButton(
              style: FilledButton.styleFrom(
                minimumSize: const Size(200, 56),
                padding: const EdgeInsets.symmetric(horizontal: 32),
              ),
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

/// The chapter band's last line, under the title: the analysis stays on this
/// computer. The band runs edge to edge, the text on the page's measure.
class _OfflineBanner extends StatelessWidget {
  const _OfflineBanner();

  @override
  Widget build(BuildContext context) {
    final colors = Theme.of(context).colorScheme;
    return ColoredBox(
      color: colors.primary,
      child: _Centered(
        child: Padding(
          padding: const EdgeInsets.fromLTRB(32, 0, 32, 14),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Padding(
                padding: const EdgeInsets.only(top: 3),
                child: Icon(
                  Icons.lock_outline,
                  size: 20,
                  color: colors.onPrimary,
                ),
              ),
              const SizedBox(width: 10),
              Expanded(
                child: Text(
                  AppLocalizations.of(context).localOnlyNotice,
                  style: TextStyle(color: colors.onPrimary),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// One numbered step of the manual: a disc with its number, the heading
/// beside it, the content under the heading, and a sumi rule above every
/// step but the first. A done step prints its disc in outline.
class _Step extends StatelessWidget {
  const _Step({
    required this.number,
    required this.heading,
    required this.child,
    this.first = false,
    this.done = false,
  });

  final int number;
  final String heading;
  final Widget child;
  final bool first;
  final bool done;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final disc = MediaQuery.textScalerOf(context).scale(34);
    return Container(
      padding: const EdgeInsets.symmetric(vertical: 18),
      decoration: BoxDecoration(
        border: first ? null : Border(top: BorderSide(color: colors.onSurface)),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          ExcludeSemantics(
            child: Container(
              width: disc,
              height: disc,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                color: done ? colors.surface : colors.onSurface,
                border: Border.all(
                  color: done ? colors.primary : colors.onSurface,
                  width: 2,
                ),
              ),
              child: Text(
                '$number',
                style: theme.textTheme.titleMedium?.copyWith(
                  height: 1,
                  color: done ? colors.primary : colors.surface,
                ),
              ),
            ),
          ),
          const SizedBox(width: 16),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                ConstrainedBox(
                  constraints: BoxConstraints(minHeight: disc),
                  child: Align(
                    alignment: Alignment.centerLeft,
                    child: Semantics(
                      header: true,
                      child: Text(heading, style: theme.textTheme.titleMedium),
                    ),
                  ),
                ),
                const SizedBox(height: 8),
                child,
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// A chosen path printed in the tinted answer field, with its change button
/// at the end, the way a manual prints the value you should see.
class _Answer extends StatelessWidget {
  const _Answer({
    required this.label,
    required this.path,
    required this.action,
  });

  final String label;
  final String path;
  final Widget action;

  @override
  Widget build(BuildContext context) {
    final page = Theme.of(context);
    final colors = page.colorScheme;
    // The field is its own sheet: its button and focus ring print in the
    // field's text color, which keeps its contrast at high contrast too.
    final field = colors.copyWith(
      primary: colors.onPrimaryContainer,
      onPrimary: colors.primaryContainer,
      surface: colors.primaryContainer,
      onSurface: colors.onPrimaryContainer,
    );
    return Theme(
      data: themeFromScheme(field).copyWith(textTheme: page.textTheme),
      child: _field(colors),
    );
  }

  Widget _field(ColorScheme colors) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.fromLTRB(14, 6, 6, 6),
      decoration: BoxDecoration(
        color: colors.primaryContainer,
        borderRadius: pageCorner,
      ),
      child: Wrap(
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 12,
        runSpacing: 4,
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 6),
            child: Text.rich(
              TextSpan(
                text: '$label: ',
                children: [TextSpan(text: path, style: monoStyle)],
              ),
              style: TextStyle(color: colors.onPrimaryContainer),
            ),
          ),
          action,
        ],
      ),
    );
  }
}

/// Before a folder is chosen: the drop target with the picker button. After:
/// the folder in the answer field, the step folded to that one line.
class _FolderStep extends StatelessWidget {
  const _FolderStep({
    required this.buttonKey,
    required this.folder,
    required this.dragging,
    required this.refusal,
    required this.busy,
    required this.onChoose,
  });

  final GlobalKey buttonKey;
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
    // Filled while it is the step's only action, tonal beside the answer.
    final choose = selected == null
        ? FilledButton(
            key: buttonKey,
            onPressed: busy ? null : onChoose,
            child: Text(l10n.chooseFolder),
          )
        : FilledButton.tonal(
            key: buttonKey,
            onPressed: busy ? null : onChoose,
            // Its spoken name holds the visible word and says what changes.
            child: Semantics(
              label: l10n.changeFolderLabel,
              excludeSemantics: true,
              child: Text(l10n.changeFolder),
            ),
          );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        AnimatedContainer(
          key: const ValueKey('drop-zone'),
          duration: const Duration(milliseconds: 120),
          width: double.infinity,
          padding: selected == null && !dragging
              ? const EdgeInsets.all(16)
              : EdgeInsets.zero,
          decoration: BoxDecoration(
            color: dragging ? colors.primaryContainer : null,
            border: selected == null || dragging
                ? Border.all(
                    color: dragging ? colors.primary : colors.outline,
                    width: dragging ? 2 : 1,
                  )
                : null,
            borderRadius: pageCorner,
          ),
          // primaryContainer is dark at high contrast, so while it shows, the
          // text on it is onPrimaryContainer.
          child: DefaultTextStyle.merge(
            style: dragging
                ? TextStyle(color: colors.onPrimaryContainer)
                : null,
            child: dragging
                ? Padding(
                    padding: const EdgeInsets.all(20),
                    child: Text(l10n.dropActive),
                  )
                : selected == null
                ? Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(l10n.dropHint),
                      const SizedBox(height: 12),
                      Wrap(
                        spacing: 16,
                        runSpacing: 8,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          choose,
                          Text(
                            l10n.noFolderSelected,
                            style: theme.textTheme.bodySmall,
                          ),
                        ],
                      ),
                    ],
                  )
                : _Answer(
                    label: l10n.selectedFolder,
                    path: selected.path,
                    action: choose,
                  ),
          ),
        ),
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
    );
  }
}

/// Where run folders go, and behind a disclosure, what stays on disk and what
/// the system keeps outside the app.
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
    final note = Theme.of(context).textTheme.bodySmall;
    // The system folder panel keeps a record of its own, outside the app.
    final osMemory = switch (Theme.of(context).platform) {
      TargetPlatform.macOS => l10n.osMemoryMac,
      TargetPlatform.windows => l10n.osMemoryWindows,
      _ => null,
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Answer(
          label: l10n.outputLocation,
          path: root.path,
          action: FilledButton.tonal(
            onPressed: busy ? null : onChange,
            child: Text(l10n.changeOutput),
          ),
        ),
        const SizedBox(height: 8),
        Text(l10n.outputNewFolder, style: note),
        PageDisclosure(
          tileKey: const ValueKey('output-files'),
          title: l10n.outputAboutFiles,
          children: [
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12),
              child: Text(l10n.outputRemains, style: note),
            ),
            if (osMemory != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(12, 6, 12, 0),
                child: Text(osMemory, style: note),
              ),
          ],
        ),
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
        // The manual's caution mark, then the problem in the error ink.
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Padding(
              padding: const EdgeInsets.only(top: 2, right: 8),
              child: Icon(
                Icons.warning_amber_rounded,
                color: Theme.of(context).colorScheme.error,
              ),
            ),
            Expanded(
              child: Semantics(
                liveRegion: true,
                child: Text(
                  message,
                  style: TextStyle(color: Theme.of(context).colorScheme.error),
                ),
              ),
            ),
          ],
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
              Text(
                counted,
                key: const ValueKey('scan-progress'),
                style: monoStyle,
              ),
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
