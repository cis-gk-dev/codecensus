import 'dart:io';

import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:path/path.dart' as p;
import 'package:url_launcher/url_launcher.dart';

import '../app_language.dart';
import '../l10n/app_localizations.dart';
import '../scan/dropped_items.dart';
import '../scan/preflight.dart';
import '../scan/scan_controller.dart';
import '../scan/scan_progress.dart';
import '../scan/scan_request.dart';
import 'app_theme.dart';
import 'done_view.dart';
import 'failure_view.dart';
import 'focus_ring.dart';
import 'folder_drop_area.dart';
import 'info_dialog.dart';
import 'language_switch.dart';
import 'plain_confirmation.dart';
import 'privacy_choice.dart';
import 'summary_view.dart';

export 'privacy_choice.dart' show privacyExampleHashed;

/// Returns the folder the user picked, or null when they cancelled.
typedef FolderPicker = Future<String?> Function();

/// The app's one screen. It shows one stage at a time, sized to fit the
/// window: the setup (folder, names, save location, start), the running
/// scan in place of the folder panel, then the result or the failure.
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
  /// The choose-folder button, kept as one element when the folder panel
  /// changes from empty to chosen, so the keyboard focus stays on it.
  final _chooseButton = GlobalKey();

  /// Only scrolls at very large text, when a stage is taller than the window.
  final _scroll = ScrollController();

  ScanController get controller => widget.controller;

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

  /// Scrolls the focused control fully into view, with its focus ring,
  /// whichever side of the view it is on. Tab traversal only scrolls toward
  /// the direction of travel, so when the order wraps round through the top
  /// bar, the control it lands on can be above (or, going back, below) the
  /// view. A control taller than the view shows from its top.
  void _revealFocus() {
    final context = FocusManager.instance.primaryFocus?.context;
    if (context == null || !context.mounted || !_scroll.hasClients) return;
    if (Scrollable.maybeOf(context)?.position != _scroll.position) return;
    final box = context.findRenderObject();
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
    final path = await widget.pickFolder();
    if (path != null) controller.chooseFolder(Directory(path));
  }

  Future<void> _chooseOutput() async {
    final path = await widget.pickOutputFolder();
    if (path != null) controller.chooseOutputRoot(Directory(path));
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
  }

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    return Scaffold(
      appBar: topBar(context, l10n.appTitle, widget.language),
      body: FolderDropArea(
        onDropped: controller.chooseDropped,
        builder: (context, dragging) => ListenableBuilder(
          listenable: controller,
          builder: (context, _) {
            final state = controller.state;
            final stage = switch (state) {
              Succeeded(
                :final folder,
                :final summary,
                :final outDir,
                :final partial,
                :final stderrTail,
              ) =>
                DoneView(
                  key: ValueKey(outDir.path),
                  summary: summary,
                  outDir: outDir,
                  partial: partial,
                  stderrTail: stderrTail,
                  openLocation: widget.openLocation,
                  onRetry: () => _start(context),
                  onNewScan: () => controller.chooseFolder(folder),
                ),
              Failed(:final folder, :final failure) => FailureView(
                failure: failure,
                onRetry: () => _start(context),
                onResetToDefaults: controller.resetToDefaults,
                onBack: () => controller.chooseFolder(folder),
              ),
              _ => _Setup(
                state: state,
                dragging: dragging,
                chooseButton: _chooseButton,
                controller: controller,
                onChoose: _choose,
                onChooseOutput: _chooseOutput,
                onStart: () => _start(context),
              ),
            };
            return _Fit(controller: _scroll, child: stage);
          },
        ),
      ),
    );
  }
}

/// Centres [child] in the window. It fits at ordinary text sizes; at very
/// large text it scrolls rather than cut anything off.
class _Fit extends StatelessWidget {
  const _Fit({required this.controller, required this.child});

  final ScrollController controller;
  final Widget child;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) => SingleChildScrollView(
      controller: controller,
      child: ConstrainedBox(
        constraints: BoxConstraints(minHeight: box.maxHeight),
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: pageMeasure),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 32, vertical: 24),
              child: child,
            ),
          ),
        ),
      ),
    ),
  );
}

/// Before and during a scan: the folder panel (the scan's progress while it
/// runs), the two settings, and the start button.
class _Setup extends StatelessWidget {
  const _Setup({
    required this.state,
    required this.dragging,
    required this.chooseButton,
    required this.controller,
    required this.onChoose,
    required this.onChooseOutput,
    required this.onStart,
  });

  final ScanState state;
  final bool dragging;
  final GlobalKey chooseButton;
  final ScanController controller;
  final VoidCallback onChoose;
  final VoidCallback onChooseOutput;
  final VoidCallback onStart;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final scanning = state is Scanning || state is Cancelling;
    final folder = switch (state) {
      FolderChosen(:final folder) ||
      Scanning(:final folder) ||
      Cancelling(:final folder) ||
      Cancelled(:final folder) ||
      Refused(:final folder) => folder,
      _ => null,
    };
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (scanning)
          _Working(state: state)
        else
          _FolderPanel(
            buttonKey: chooseButton,
            folder: folder,
            dragging: dragging,
            onChoose: onChoose,
          ),
        if (controller.dropRefusal case final refusal? when !scanning) ...[
          const SizedBox(height: 8),
          _Problem(
            key: const ValueKey('drop-refused'),
            text: switch (refusal) {
              DropRefusal.notAFolder => l10n.dropRefusedNotAFolder,
              DropRefusal.severalItems => l10n.dropRefusedSeveral,
            },
          ),
        ],
        const SizedBox(height: 28),
        _Setting(
          label: l10n.namesLabel,
          child: PrivacyChoice(
            privacy: controller.privacy,
            enabled: !scanning,
            onChanged: controller.choosePrivacy,
          ),
        ),
        const SizedBox(height: 20),
        _Setting(
          label: l10n.outputLocation,
          child: _OutputRow(
            root: controller.outputRoot,
            busy: scanning,
            onChange: onChooseOutput,
          ),
        ),
        const SizedBox(height: 32),
        if (state case Refused(:final problem)) ...[
          _PreflightProblem(
            problem: problem,
            onChooseFolder: onChoose,
            onChooseOutput: onChooseOutput,
          ),
          const SizedBox(height: 16),
        ],
        if (state is Cancelled) ...[
          Semantics(
            liveRegion: true,
            child: Text(l10n.scanCancelled, textAlign: TextAlign.center),
          ),
          const SizedBox(height: 12),
        ],
        if (scanning)
          OutlinedButton(
            style: OutlinedButton.styleFrom(minimumSize: const Size(0, 56)),
            onPressed: state is Scanning ? controller.cancel : null,
            child: Text(l10n.cancelScan),
          )
        else
          FilledButton(
            style: FilledButton.styleFrom(minimumSize: const Size(0, 56)),
            onPressed: folder != null ? onStart : null,
            child: Text(l10n.startScan),
          ),
      ],
    );
  }
}

/// A setting: its label in a narrow column, the control beside it. When the
/// window is narrow or the text large, the label sits above.
class _Setting extends StatelessWidget {
  const _Setting({required this.label, required this.child});

  final String label;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final labelWidth = MediaQuery.textScalerOf(context).scale(88);
    final title = Semantics(
      header: true,
      child: Text(label, style: theme.textTheme.titleSmall),
    );
    return LayoutBuilder(
      builder: (context, box) => box.maxWidth < labelWidth * 5
          ? Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [title, const SizedBox(height: 6), child],
            )
          : Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SizedBox(
                  width: labelWidth,
                  child: Padding(
                    padding: const EdgeInsets.only(top: 10),
                    child: title,
                  ),
                ),
                Expanded(child: child),
              ],
            ),
    );
  }
}

/// The big target at the top: drop a folder or choose one. Once chosen, it
/// shows the folder's name and path, and still takes a drop.
class _FolderPanel extends StatelessWidget {
  const _FolderPanel({
    required this.buttonKey,
    required this.folder,
    required this.dragging,
    required this.onChoose,
  });

  final GlobalKey buttonKey;
  final Directory? folder;
  final bool dragging;
  final VoidCallback onChoose;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final selected = folder;
    final muted = colors.onSurfaceVariant;
    final Widget content;
    if (dragging) {
      content = Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(Icons.file_download_outlined, size: 40, color: colors.primary),
          const SizedBox(height: 8),
          Text(
            l10n.dropActive,
            style: theme.textTheme.titleMedium?.copyWith(
              color: colors.onPrimaryContainer,
            ),
          ),
        ],
      );
    } else if (selected == null) {
      content = Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(Icons.folder_outlined, size: 40, color: colors.primary),
          const SizedBox(height: 8),
          Text(l10n.dropTitle, style: theme.textTheme.titleMedium),
          Text(
            l10n.dropOr,
            style: theme.textTheme.bodySmall?.copyWith(color: muted),
          ),
          const SizedBox(height: 8),
          FilledButton(
            key: buttonKey,
            onPressed: onChoose,
            child: Text(l10n.chooseFolder),
          ),
        ],
      );
    } else {
      final name = p.basename(selected.path);
      content = Row(
        children: [
          Icon(Icons.folder, size: 40, color: colors.primary),
          const SizedBox(width: 16),
          Expanded(
            child: Semantics(
              label: '${l10n.selectedFolder}: ${selected.path}',
              excludeSemantics: true,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(name, style: theme.textTheme.titleMedium),
                  Text(
                    selected.path,
                    key: const ValueKey('selected-folder'),
                    style: monoStyle.copyWith(fontSize: 13, color: muted),
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(width: 12),
          FilledButton.tonal(
            key: buttonKey,
            onPressed: onChoose,
            // Its spoken name holds the visible word and says what changes.
            child: Semantics(
              label: l10n.changeFolderLabel,
              excludeSemantics: true,
              child: Text(l10n.changeFolder),
            ),
          ),
        ],
      );
    }
    return AnimatedContainer(
      key: const ValueKey('drop-zone'),
      duration: const Duration(milliseconds: 120),
      constraints: BoxConstraints(
        minHeight: selected == null || dragging ? 180 : 0,
      ),
      padding: const EdgeInsets.all(20),
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: dragging || selected != null
            ? colors.primaryContainer
            : colors.surfaceContainerLowest,
        border: Border.all(
          color: dragging ? colors.primary : colors.outlineVariant,
          width: dragging ? 2 : 1,
        ),
        borderRadius: pageCorner,
      ),
      child: content,
    );
  }
}

/// Where run folders go, with its change button and a note on what stays.
class _OutputRow extends StatelessWidget {
  const _OutputRow({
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
    return Row(
      children: [
        Expanded(
          child: Text(
            root.path,
            key: const ValueKey('output-root'),
            style: monoStyle.copyWith(fontSize: 13),
          ),
        ),
        const SizedBox(width: 8),
        TextButton(
          key: const ValueKey('change-output'),
          onPressed: busy ? null : onChange,
          child: Semantics(
            label: l10n.changeOutput,
            excludeSemantics: true,
            child: Text(l10n.changeShort),
          ),
        ),
        InfoButton(
          key: const ValueKey('about-output'),
          label: l10n.aboutOutput,
          onPressed: () => showInfo(
            context,
            title: l10n.aboutOutput,
            lines: [l10n.outputNewFolder, l10n.outputRemains, ?osMemory],
          ),
        ),
      ],
    );
  }
}

/// A short problem in the error ink, with its mark.
class _Problem extends StatelessWidget {
  const _Problem({super.key, required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    final error = Theme.of(context).colorScheme.error;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Padding(
          padding: const EdgeInsets.only(top: 2, right: 8),
          child: Icon(Icons.warning_amber_rounded, color: error, size: 20),
        ),
        Expanded(
          child: Semantics(
            liveRegion: true,
            child: Text(text, style: TextStyle(color: error)),
          ),
        ),
      ],
    );
  }
}

/// Why the scan did not start, with the one action that recovers.
class _PreflightProblem extends StatelessWidget {
  const _PreflightProblem({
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
        _Problem(text: message),
        const SizedBox(height: 8),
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

/// The running scan, in the folder panel's place: a bar that moves even
/// when no count has arrived, and the counts once one has.
class _Working extends StatelessWidget {
  const _Working({required this.state});

  final ScanState state;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final progress = switch (state) {
      Scanning(:final progress) => progress,
      _ => const ProgressUnknown(),
    };
    final counted = switch (progress) {
      ProgressCounted(:final done, :final total) => (done, total),
      _ => null,
    };
    // Only the label is a live region. The count changes many times a
    // second, so it is left to be read on demand.
    return Container(
      constraints: const BoxConstraints(minHeight: 180),
      padding: const EdgeInsets.all(24),
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: colors.primaryContainer,
        borderRadius: pageCorner,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Semantics(
            liveRegion: true,
            child: Text(
              state is Cancelling ? l10n.cancelling : l10n.scanning,
              style: theme.textTheme.titleMedium?.copyWith(
                color: colors.onPrimaryContainer,
              ),
            ),
          ),
          const SizedBox(height: 16),
          ExcludeSemantics(
            child: ClipRRect(
              borderRadius: BorderRadius.circular(4),
              child: LinearProgressIndicator(
                value: counted == null || counted.$2 == 0
                    ? null
                    : counted.$1 / counted.$2,
                minHeight: 8,
                backgroundColor: colors.surface,
              ),
            ),
          ),
          if (counted != null) ...[
            const SizedBox(height: 12),
            Text(
              l10n.scanProgress(counted.$1, counted.$2),
              key: const ValueKey('scan-progress'),
              style: monoStyle.copyWith(color: colors.onPrimaryContainer),
            ),
          ],
        ],
      ),
    );
  }
}
