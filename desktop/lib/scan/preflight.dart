import 'dart:io';

import 'package:path/path.dart' as p;

/// Why a scan cannot start. Each one names what the user changes to recover:
/// the input folder or the output location.
enum PreflightProblem {
  inputMissing(fixesInput: true),
  inputNotFolder(fixesInput: true),
  inputUnreadable(fixesInput: true),
  outputInsideInput(fixesInput: false),
  outputNotWritable(fixesInput: false);

  const PreflightProblem({required this.fixesInput});

  /// True when the user recovers by choosing another input folder, false when
  /// by choosing another output location.
  final bool fixesInput;
}

typedef Preflight = Future<PreflightProblem?> Function(
  Directory input,
  Directory outputRoot,
);

/// Checks, before the scanner starts, that [input] is a readable folder, that
/// run folders will be made outside it and that [outputRoot] is writable.
/// Returns the first problem, or null.
///
/// Nothing is created inside [input]: the "outside" check runs before the
/// writable check, which may create [outputRoot].
Future<PreflightProblem?> checkScanInputs(
  Directory input,
  Directory outputRoot,
) async {
  switch (await FileSystemEntity.type(input.path)) {
    case FileSystemEntityType.notFound:
      return PreflightProblem.inputMissing;
    case FileSystemEntityType.directory:
      break;
    default:
      return PreflightProblem.inputNotFolder;
  }
  try {
    // One listing step is enough to see a permission error; it never reads
    // a file.
    await for (final _ in input.list(followLinks: false)) {
      break;
    }
  } on FileSystemException {
    return PreflightProblem.inputUnreadable;
  }
  final realInput = await input.resolveSymbolicLinks();
  final realOutput = await _resolveExisting(outputRoot);
  if (_sameOrInside(realInput, realOutput)) {
    return PreflightProblem.outputInsideInput;
  }
  try {
    await outputRoot.create(recursive: true);
    final probe = await outputRoot.createTemp('.codecensus-probe-');
    await probe.delete();
  } on FileSystemException {
    return PreflightProblem.outputNotWritable;
  }
  return null;
}

/// The real path of [dir], following symbolic links. The part of the path
/// that does not exist yet is appended as written.
Future<String> _resolveExisting(Directory dir) async {
  final missing = <String>[];
  var current = p.absolute(dir.path);
  while (!await Directory(current).exists()) {
    final parent = p.dirname(current);
    if (parent == current) break;
    missing.add(p.basename(current));
    current = parent;
  }
  final real = await Directory(current).resolveSymbolicLinks();
  return p.joinAll([real, ...missing.reversed]);
}

/// macOS and Windows volumes ignore case by default. Comparing without case
/// can only refuse more, never less.
bool _sameOrInside(String root, String candidate) {
  String norm(String path) => p.normalize(
    Platform.isMacOS || Platform.isWindows ? path.toLowerCase() : path,
  );
  final r = norm(root);
  final c = norm(candidate);
  return r == c || p.isWithin(r, c);
}
