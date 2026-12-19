import 'dart:io';

/// Prefix of every run folder, so the user can tell them apart in the output
/// location.
const runFolderPrefix = 'codecensus-';

/// Makes a new folder for one run inside [outputRoot] (created when missing)
/// and returns it.
///
/// The name is the local time plus a random suffix and holds nothing of the
/// input path: `codecensus-20261219-153012-a1b2c3`. `createTemp` makes the
/// folder atomically and fails instead of reusing one that exists, so an
/// earlier run's folder is never reused or overwritten.
Future<Directory> createRunFolder(
  Directory outputRoot, {
  DateTime Function() now = DateTime.now,
}) async {
  await outputRoot.create(recursive: true);
  return outputRoot.createTemp('$runFolderPrefix${_stamp(now())}-');
}

String _stamp(DateTime t) {
  String two(int n) => n.toString().padLeft(2, '0');
  return '${t.year.toString().padLeft(4, '0')}${two(t.month)}${two(t.day)}'
      '-${two(t.hour)}${two(t.minute)}${two(t.second)}';
}
