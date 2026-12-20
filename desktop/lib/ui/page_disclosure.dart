import 'package:flutter/material.dart';

import 'focus_ring.dart';

/// A line of the page that opens to show more: the title in the spot blue,
/// no tile chrome, the focus ring drawn inside it.
class PageDisclosure extends StatelessWidget {
  const PageDisclosure({
    super.key,
    this.tileKey,
    required this.title,
    required this.children,
  });

  /// The key of the tile itself, which tests and the keyboard find.
  final Key? tileKey;
  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    return FocusRing(
      inset: true,
      child: Theme(
        data: theme.copyWith(dividerColor: Colors.transparent),
        child: ExpansionTile(
          key: tileKey,
          title: Text(
            title,
            style: theme.textTheme.titleSmall?.copyWith(color: colors.primary),
          ),
          iconColor: colors.primary,
          collapsedIconColor: colors.primary,
          // Clear of the focus ring drawn inside the tile.
          tilePadding: const EdgeInsets.symmetric(horizontal: 12),
          childrenPadding: const EdgeInsets.only(bottom: 8),
          expandedAlignment: Alignment.centerLeft,
          expandedCrossAxisAlignment: CrossAxisAlignment.start,
          children: children,
        ),
      ),
    );
  }
}
