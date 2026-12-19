import 'dart:io';

/// What dropping items on the window means for the selection.
sealed class DropOutcome {
  const DropOutcome();
}

/// Exactly one folder was dropped.
class DroppedFolder extends DropOutcome {
  const DroppedFolder(this.folder);

  final Directory folder;
}

/// The drop is not one folder. The selection stays as it was.
class DropRefused extends DropOutcome {
  const DropRefused(this.reason);

  final DropRefusal reason;
}

/// Nothing usable was dropped (an empty list). No message is shown.
class DroppedNothing extends DropOutcome {
  const DroppedNothing();
}

/// One folder per scan: a file, or several items, are refused.
enum DropRefusal { notAFolder, severalItems }

/// Decides what a drop of [paths] selects. A symbolic link to a folder counts
/// as a folder.
Future<DropOutcome> classifyDrop(List<String> paths) async {
  if (paths.isEmpty) return const DroppedNothing();
  if (paths.length > 1) return const DropRefused(DropRefusal.severalItems);
  final isFolder =
      await FileSystemEntity.type(paths.single) ==
      FileSystemEntityType.directory;
  return isFolder
      ? DroppedFolder(Directory(paths.single))
      : const DropRefused(DropRefusal.notAFolder);
}
