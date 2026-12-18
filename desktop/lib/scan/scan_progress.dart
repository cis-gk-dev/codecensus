/// How far a scan has got, as far as the scanner has said.
sealed class ScanProgress {
  const ScanProgress();
}

/// No progress line has arrived yet, or none could be read.
class ProgressUnknown extends ScanProgress {
  const ProgressUnknown();

  @override
  bool operator ==(Object other) => other is ProgressUnknown;

  @override
  int get hashCode => (ProgressUnknown).hashCode;
}

/// The latest `progress: <done>/<total> files scanned` line.
class ProgressCounted extends ScanProgress {
  const ProgressCounted(this.done, this.total);

  final int done;
  final int total;

  @override
  bool operator ==(Object other) =>
      other is ProgressCounted && other.done == done && other.total == total;

  @override
  int get hashCode => Object.hash(done, total);

  @override
  String toString() => 'ProgressCounted($done/$total)';
}

/// With several roots the CLI adds a prefix: `progress: root 1/2: 3/10 files
/// scanned`. The counts then belong to that root.
final _progressLine = RegExp(
  r'^progress: (?:root \d+/\d+: )?(\d+)/(\d+) files scanned$',
);

/// The count in one stderr line, or null for any other line. Garbled,
/// unknown or out-of-range lines are not progress and are never an error.
ProgressCounted? parseProgressLine(String line) {
  final match = _progressLine.firstMatch(line.trimRight());
  if (match == null) return null;
  final done = int.tryParse(match.group(1)!);
  final total = int.tryParse(match.group(2)!);
  if (done == null || total == null || total <= 0 || done > total) return null;
  return ProgressCounted(done, total);
}
