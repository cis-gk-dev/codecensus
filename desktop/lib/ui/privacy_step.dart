import 'package:flutter/material.dart';

import '../l10n/app_localizations.dart';
import '../scan/scan_request.dart';
import 'app_theme.dart';
import 'page_disclosure.dart';
import 'privacy_text.dart';

/// The identifier a `hashed` report would show for the made-up example file
/// (`privacyExamplePath` in the ARB files, one per language). Not a real scan:
/// the identifier only has the shape of the real one (16 hex characters), and
/// the real one changes with every scan.
const privacyExampleHashed = 'a3f19c7e02b58d64';

/// The levels in the order the choice lists them: the default first.
const _levelOrder = [Privacy.hashed, Privacy.aggregate, Privacy.plain];

/// What the report holds at the selected level: Figure 1, a made-up example
/// whose caption names the level's effect, and its legend. The full notes and
/// the choice of level open under the disclosure; the figure is always in
/// view, so the selected level is never hidden by the collapse.
class PrivacyStep extends StatelessWidget {
  const PrivacyStep({
    super.key,
    required this.privacy,
    required this.enabled,
    required this.onChanged,
  });

  final Privacy privacy;
  final bool enabled;
  final ValueChanged<Privacy> onChanged;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final notes = switch (privacy) {
      Privacy.hashed => [
        l10n.privacyHashedLead,
        l10n.privacyHashedLinkable,
        l10n.privacyHashedClear,
      ],
      Privacy.aggregate => [
        l10n.privacyAggregateLead,
        l10n.privacyAggregateClear,
      ],
      Privacy.plain => [l10n.privacyPlainLead, l10n.privacyPlainAuthors],
    };
    final (caption, legend) = switch (privacy) {
      Privacy.hashed => (
        l10n.figureHashed,
        [
          (l10n.legendReplaced, l10n.legendNames),
          (l10n.legendKept, l10n.legendPublic),
        ],
      ),
      Privacy.aggregate => (
        l10n.figureAggregate,
        [
          (l10n.legendOmitted, l10n.legendNames),
          (l10n.legendKept, l10n.legendPublic),
        ],
      ),
      Privacy.plain => (
        l10n.figurePlain,
        [
          (l10n.legendKept, l10n.legendNames),
          (l10n.legendOmitted, l10n.legendAuthors),
        ],
      ),
    };
    final shown = switch (privacy) {
      Privacy.hashed => const _Specimen.mono(privacyExampleHashed),
      Privacy.aggregate => _Specimen.prose(l10n.privacyExampleAggregate),
      Privacy.plain => _Specimen.mono(l10n.privacyExamplePath),
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(l10n.privacyContents),
        const SizedBox(height: 12),
        // The figure: a reversed caption bar that states what it shows, the
        // original path on the left, what the report prints on the right,
        // and a legend of what is replaced and what is kept.
        DecoratedBox(
          key: const ValueKey('privacy-figure'),
          decoration: BoxDecoration(
            border: Border.all(color: colors.onSurface),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              ColoredBox(
                color: colors.onSurface,
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 14,
                    vertical: 4,
                  ),
                  child: Text(
                    caption,
                    key: const ValueKey('privacy-current'),
                    style: theme.textTheme.labelLarge?.copyWith(
                      color: colors.surface,
                    ),
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 12, 16, 12),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    _Diagram(
                      original: _Specimen.mono(
                        l10n.privacyExamplePath,
                        marked: privacy != Privacy.plain,
                      ),
                      shown: shown,
                    ),
                    const SizedBox(height: 12),
                    Divider(height: 1, color: colors.outlineVariant),
                    for (final (term, what) in legend) ...[
                      const SizedBox(height: 6),
                      Text.rich(
                        TextSpan(
                          children: [
                            TextSpan(
                              text: term,
                              style: TextStyle(
                                color: colors.primary,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                            TextSpan(text: '　$what'),
                          ],
                        ),
                        style: theme.textTheme.bodySmall,
                      ),
                    ],
                  ],
                ),
              ),
            ],
          ),
        ),
        const SizedBox(height: 4),
        PageDisclosure(
          tileKey: const ValueKey('advanced-settings'),
          title: l10n.advancedSettingsTitle,
          children: [
            for (final note in notes)
              Padding(
                padding: const EdgeInsets.fromLTRB(12, 0, 12, 8),
                child: _Note(note),
              ),
            RadioGroup<Privacy>(
              groupValue: privacy,
              onChanged: (level) {
                if (enabled && level != null) onChanged(level);
              },
              child: Column(
                children: [
                  for (final level in _levelOrder)
                    RadioListTile<Privacy>(
                      key: ValueKey('privacy-${level.cliValue}'),
                      value: level,
                      enabled: enabled,
                      contentPadding: const EdgeInsets.symmetric(
                        horizontal: 12,
                      ),
                      title: Text(privacyName(l10n, level)),
                      subtitle: Text(switch (level) {
                        Privacy.aggregate => l10n.privacyOptionAggregate,
                        Privacy.hashed => l10n.privacyOptionHashed,
                        Privacy.plain => l10n.privacyOptionPlain,
                      }),
                    ),
                ],
              ),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12),
              child: Text(
                l10n.privacyNotSaved,
                style: theme.textTheme.bodySmall,
              ),
            ),
          ],
        ),
      ],
    );
  }
}

/// One side of the figure: a value as it would be printed. [marked] puts the
/// amber marker under a value the report replaces.
class _Specimen {
  const _Specimen.mono(this.text, {this.marked = false}) : mono = true;
  const _Specimen.prose(this.text) : mono = false, marked = false;

  final String text;
  final bool mono;
  final bool marked;
}

/// Original on the left, report on the right, a blue leader arrow between;
/// stacked with the arrow pointing down when the figure is narrow, as it is
/// at large text.
class _Diagram extends StatelessWidget {
  const _Diagram({required this.original, required this.shown});

  final _Specimen original;
  final _Specimen shown;

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final left = _Labeled(l10n.privacyExampleOriginal, original);
    final right = _Labeled(l10n.privacyExampleReport, shown, report: true);
    return LayoutBuilder(
      builder: (context, box) {
        if (box.maxWidth >= MediaQuery.textScalerOf(context).scale(440)) {
          // A hash is short: it keeps its own width and the path takes the
          // rest. Two paths share the row evenly.
          final short = shown.text.length <= 24;
          return Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(child: left),
              const _Arrow(down: false),
              short ? right : Expanded(child: right),
            ],
          );
        }
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [left, const _Arrow(down: true), right],
        );
      },
    );
  }
}

class _Labeled extends StatelessWidget {
  const _Labeled(this.label, this.value, {this.report = false});

  final String label;
  final _Specimen value;

  /// The report's side prints in the spot blue.
  final bool report;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    final marker = MediaQuery.highContrastOf(context)
        ? colors.onSurface
        : markerAmber;
    // "Original path: …" and "Shown in the report: …" read as one line each.
    return Semantics(
      label: '$label: ${value.text}',
      excludeSemantics: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            label,
            style: theme.textTheme.bodySmall?.copyWith(
              color: colors.onSurfaceVariant,
            ),
          ),
          const SizedBox(height: 2),
          Container(
            padding: const EdgeInsets.only(bottom: 2),
            decoration: value.marked
                ? BoxDecoration(
                    border: Border(bottom: BorderSide(color: marker, width: 4)),
                  )
                : null,
            child: Text(
              value.text,
              style: value.mono
                  ? monoStyle.copyWith(
                      fontSize: 15,
                      fontWeight: report ? FontWeight.w700 : null,
                      color: report ? colors.primary : colors.onSurface,
                    )
                  : null,
            ),
          ),
        ],
      ),
    );
  }
}

class _Arrow extends StatelessWidget {
  const _Arrow({required this.down});

  final bool down;

  @override
  Widget build(BuildContext context) {
    return ExcludeSemantics(
      child: Padding(
        padding: down
            ? const EdgeInsets.symmetric(vertical: 6)
            : const EdgeInsets.fromLTRB(10, 30, 10, 0),
        child: CustomPaint(
          size: down ? const Size(16, 28) : const Size(36, 16),
          painter: _ArrowPainter(Theme.of(context).colorScheme.primary, down),
        ),
      ),
    );
  }
}

class _ArrowPainter extends CustomPainter {
  _ArrowPainter(this.color, this.down);

  final Color color;
  final bool down;

  @override
  void paint(Canvas canvas, Size size) {
    final stroke = Paint()
      ..color = color
      ..strokeWidth = 2;
    final fill = Paint()..color = color;
    final head = Path();
    if (down) {
      final x = size.width / 2;
      canvas.drawLine(Offset(x, 0), Offset(x, size.height - 8), stroke);
      head
        ..moveTo(x - 6, size.height - 9)
        ..lineTo(x + 6, size.height - 9)
        ..lineTo(x, size.height)
        ..close();
    } else {
      final y = size.height / 2;
      canvas.drawLine(Offset(0, y), Offset(size.width - 8, y), stroke);
      head
        ..moveTo(size.width - 9, y - 6)
        ..lineTo(size.width - 9, y + 6)
        ..lineTo(size.width, y)
        ..close();
    }
    canvas.drawPath(head, fill);
  }

  @override
  bool shouldRepaint(_ArrowPainter old) =>
      old.color != color || old.down != down;
}

/// A note under the figure, marked with a small blue square.
class _Note extends StatelessWidget {
  const _Note(this.text);

  final String text;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final size = theme.textTheme.bodySmall?.fontSize ?? 13;
    final line = MediaQuery.textScalerOf(context).scale(size * 1.6);
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SizedBox(
          height: line,
          child: Center(
            child: Container(
              width: 6,
              height: 6,
              color: theme.colorScheme.primary,
            ),
          ),
        ),
        const SizedBox(width: 10),
        Expanded(child: Text(text, style: theme.textTheme.bodySmall)),
      ],
    );
  }
}
