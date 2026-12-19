import 'package:desktop_drop/desktop_drop.dart';
import 'package:flutter/widgets.dart';

/// Accepts items dropped anywhere on [child]'s area and tells [builder]
/// whether a drag is over the window, so it can show where to drop. What a
/// drop means is not decided here: [onDropped] gets the paths.
class FolderDropArea extends StatefulWidget {
  const FolderDropArea({
    super.key,
    required this.onDropped,
    required this.builder,
  });

  final void Function(List<String> paths) onDropped;
  final Widget Function(BuildContext context, bool dragging) builder;

  @override
  State<FolderDropArea> createState() => _FolderDropAreaState();
}

class _FolderDropAreaState extends State<FolderDropArea> {
  bool _dragging = false;

  void _drag(bool dragging) {
    if (_dragging != dragging) setState(() => _dragging = dragging);
  }

  @override
  Widget build(BuildContext context) {
    return DropTarget(
      onDragEntered: (_) => _drag(true),
      onDragExited: (_) => _drag(false),
      onDragDone: (details) {
        _drag(false);
        widget.onDropped([for (final item in details.files) item.path]);
      },
      child: widget.builder(context, _dragging),
    );
  }
}
