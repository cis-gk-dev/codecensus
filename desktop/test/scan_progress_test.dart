import 'package:codecensus_desktop/scan/scan_progress.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('parseProgressLine', () {
    test('reads the CLI line', () {
      expect(
        parseProgressLine('progress: 1916/18780 files scanned'),
        const ProgressCounted(1916, 18780),
      );
    });

    test('reads the multi-root prefix and a Windows line ending', () {
      expect(
        parseProgressLine('progress: root 1/2: 3/10 files scanned\r'),
        const ProgressCounted(3, 10),
      );
    });

    test('ignores everything else', () {
      for (final line in [
        '',
        'scanning 1 root(s)',
        'progress: 12/ files scanned',
        'progress: a/b files scanned',
        'progress: 5/10 files scanned and more',
        'progress: 11/10 files scanned',
        'progress: 0/0 files scanned',
        'progress: 99999999999999999999/100000000000000000000 files scanned',
        'progress: -1/10 files scanned',
        'PROGRESS: 1/2 files scanned',
        'scanned 3 files (3 counted, 0 skipped, 0 failed)',
      ]) {
        expect(parseProgressLine(line), isNull, reason: line);
      }
    });
  });
}
