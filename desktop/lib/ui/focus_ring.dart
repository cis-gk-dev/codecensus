import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';

/// The focus indicator of every control: a solid ring in the scheme's
/// primary color, [ringGap] away from the control so the background shows
/// between them. Primary keeps 3:1 against the background in both themes
/// (`high_contrast_theme_test.dart`).
const ringWidth = 3.0;
const ringGap = 2.0;

/// The shape of a focused button: its own shape, with the focus ring drawn
/// round it. A stock button only tints itself by 10%, or makes its fill a
/// little lighter, when it has the focus, which is hard to see.
class FocusRingBorder extends OutlinedBorder {
  const FocusRingBorder({required this.inner, required this.color});

  final OutlinedBorder inner;
  final Color color;

  @override
  EdgeInsetsGeometry get dimensions => inner.dimensions;

  @override
  BorderSide get side => inner.side;

  @override
  Path getInnerPath(Rect rect, {TextDirection? textDirection}) =>
      inner.getInnerPath(rect, textDirection: textDirection);

  @override
  Path getOuterPath(Rect rect, {TextDirection? textDirection}) =>
      inner.getOuterPath(rect, textDirection: textDirection);

  @override
  void paint(Canvas canvas, Rect rect, {TextDirection? textDirection}) {
    inner.paint(canvas, rect, textDirection: textDirection);
    inner
        .copyWith(
          side: BorderSide(color: color, width: ringWidth),
        )
        .paint(
          canvas,
          rect.inflate(ringGap + ringWidth),
          textDirection: textDirection,
        );
  }

  @override
  FocusRingBorder copyWith({BorderSide? side}) => FocusRingBorder(
    inner: inner.copyWith(side: side),
    color: color,
  );

  @override
  FocusRingBorder scale(double t) =>
      FocusRingBorder(inner: inner.scale(t) as OutlinedBorder, color: color);

  @override
  bool operator ==(Object other) =>
      other is FocusRingBorder && other.inner == inner && other.color == color;

  @override
  int get hashCode => Object.hash(inner, color);
}

/// Draws the focus ring round whichever control inside [child] has the
/// keyboard focus, for controls whose own focus indication is a faint tint:
/// the segments of a [SegmentedButton], and list tiles. It pads [child] to
/// make room for the ring round the controls at its edge. [inset] draws the
/// ring inside the control's edge instead, for a list tile, which the next
/// line of text follows too closely for a ring round it.
class FocusRing extends StatefulWidget {
  const FocusRing({super.key, this.inset = false, required this.child});

  final bool inset;
  final Widget child;

  @override
  State<FocusRing> createState() => _FocusRingState();
}

class _FocusRingState extends State<FocusRing> {
  @override
  void initState() {
    super.initState();
    FocusManager.instance.addListener(_changed);
    FocusManager.instance.addHighlightModeListener(_highlightChanged);
  }

  @override
  void dispose() {
    FocusManager.instance.removeListener(_changed);
    FocusManager.instance.removeHighlightModeListener(_highlightChanged);
    super.dispose();
  }

  void _changed() {
    if (mounted) setState(() {});
  }

  void _highlightChanged(FocusHighlightMode _) => _changed();

  @override
  Widget build(BuildContext context) {
    final keyboard =
        FocusManager.instance.highlightMode == FocusHighlightMode.traditional;
    final ring = _Ring(
      color: Theme.of(context).colorScheme.primary,
      inset: widget.inset,
      target: keyboard ? FocusManager.instance.primaryFocus : null,
      child: widget.child,
    );
    if (widget.inset) return ring;
    return Padding(
      padding: const EdgeInsets.all(ringGap + ringWidth),
      child: ring,
    );
  }
}

class _Ring extends SingleChildRenderObjectWidget {
  const _Ring({
    required this.color,
    required this.inset,
    required this.target,
    required super.child,
  });

  final Color color;
  final bool inset;
  final FocusNode? target;

  @override
  _RenderRing createRenderObject(BuildContext context) =>
      _RenderRing(color, inset, target);

  @override
  void updateRenderObject(BuildContext context, _RenderRing renderObject) {
    renderObject
      ..color = color
      ..inset = inset
      ..target = target;
  }
}

class _RenderRing extends RenderProxyBox {
  _RenderRing(this._color, this._inset, this._target);

  Color _color;
  set color(Color value) {
    if (value == _color) return;
    _color = value;
    markNeedsPaint();
  }

  bool _inset;
  set inset(bool value) {
    if (value == _inset) return;
    _inset = value;
    markNeedsPaint();
  }

  FocusNode? _target;
  set target(FocusNode? value) {
    _target = value;
    markNeedsPaint();
  }

  /// The focused control's box, when it is inside this one.
  RenderBox? get _focused {
    final box = _target?.context?.findRenderObject();
    if (box is! RenderBox || !box.attached || !box.hasSize) return null;
    for (RenderObject? o = box; o != null; o = o.parent) {
      if (o == this) return box;
    }
    return null;
  }

  @override
  void paint(PaintingContext context, Offset offset) {
    super.paint(context, offset);
    final focused = _focused;
    if (focused == null) return;
    final rect = MatrixUtils.transformRect(
      focused.getTransformTo(this),
      Offset.zero & focused.size,
    ).shift(offset);
    context.canvas.drawRRect(
      RRect.fromRectAndRadius(
        rect.inflate((ringGap + ringWidth / 2) * (_inset ? -1 : 1)),
        const Radius.circular(12),
      ),
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = ringWidth
        ..color = _color,
    );
  }
}
