import 'package:codecensus_desktop/l10n/app_localizations_ja.dart';
import 'package:codecensus_desktop/scan/scan_failure.dart';
import 'package:codecensus_desktop/ui/failure_responses.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('ScanFailure.fromExit', () {
    final cases = <int?, ScanFailureKind>{
      null: ScanFailureKind.scannerMissing,
      1: ScanFailureKind.scanFailed,
      2: ScanFailureKind.usageRejected,
      4: ScanFailureKind.unexpectedExit,
      42: ScanFailureKind.unexpectedExit,
      -9: ScanFailureKind.unexpectedExit,
      -11: ScanFailureKind.unexpectedExit,
      3221225477: ScanFailureKind.unexpectedExit,
    };
    for (final MapEntry(key: code, value: kind) in cases.entries) {
      test('exit $code is $kind', () {
        final failure = ScanFailure.fromExit(code, const ['line']);
        expect(failure.kind, kind);
        expect(failure.exitCode, code);
        expect(failure.stderrTail, ['line']);
      });
    }
  });

  group('failureResponse', () {
    final l10n = AppLocalizationsJa();
    final japanese = RegExp(r'[぀-ヿ一-鿿]');

    for (final kind in ScanFailureKind.values) {
      test('$kind has a Japanese message and next step', () {
        final response = failureResponse(kind);
        expect(response.message(l10n), matches(japanese));
        expect(response.nextStep(l10n), matches(japanese));
      });
    }

    test('only a usage error offers a reset to defaults', () {
      expect(
        [
          for (final kind in ScanFailureKind.values)
            if (failureResponse(kind).actions
                .contains(RecoveryAction.resetToDefaults))
              kind,
        ],
        [ScanFailureKind.usageRejected],
      );
    });
  });

  group('StderrTail', () {
    test('keeps the newest lines and drops the oldest', () {
      final tail = StderrTail(bufferedLines: 3);
      for (var i = 1; i <= 5; i++) {
        tail.add('line $i');
      }
      expect(tail.lines, ['line 3', 'line 4', 'line 5']);
    });

    test('cuts a long line and skips blank lines', () {
      final tail = StderrTail(maxLineLength: 5)
        ..add('')
        ..add('   ')
        ..add('abcdefgh');
      expect(tail.lines, ['abcde…']);
    });

    test('is a copy: later lines do not change an earlier read', () {
      final tail = StderrTail()..add('a');
      final first = tail.lines;
      tail.add('b');
      expect(first, ['a']);
    });
  });
}
