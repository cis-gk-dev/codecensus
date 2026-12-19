import 'dart:io';

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_check.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'support.dart';

Future<bool> check(
  Future<(int, String)?> Function(String) runVersion, {
  String expected = '0.1.0',
}) => bundledScannerMatches(
  '/app/codecensus',
  expectedVersion: expected,
  runVersion: runVersion,
);

void main() {
  group('bundledScannerMatches', () {
    test('accepts the built version', () async {
      expect(
        await check((_) async => (0, 'codecensus 0.1.0\nschema 0.20.0\n')),
        isTrue,
      );
    });

    test('rejects another version', () async {
      expect(await check((_) async => (0, 'codecensus 0.2.0\n')), isFalse);
    });

    test('rejects a prefix of the built version', () async {
      expect(await check((_) async => (0, 'codecensus 0.1.00\n')), isFalse);
    });

    test('without a built version it accepts any codecensus scanner', () async {
      expect(
        await check((_) async => (0, 'codecensus 9.9.9\n'), expected: ''),
        isTrue,
      );
      expect(
        await check((_) async => (0, 'something else\n'), expected: ''),
        isFalse,
      );
    });

    test('rejects a non-zero exit, a hang and an empty output', () async {
      expect(await check((_) async => (1, 'codecensus 0.1.0\n')), isFalse);
      expect(await check((_) async => null), isFalse);
      expect(await check((_) async => (0, '')), isFalse);
    });

    test('rejects a runner that throws', () async {
      expect(
        await check((_) async => throw const ProcessException('x', [])),
        isFalse,
      );
    });

    test('rejects a scanner file that does not exist', () async {
      expect(
        await bundledScannerMatches(
          '${Directory.systemTemp.path}${Platform.pathSeparator}no-such-scanner',
        ),
        isFalse,
      );
    });
  });

  testWidgets('an unusable scanner shows the missing-scanner screen', (
    tester,
  ) async {
    final controller = ScanController(
      runScan: (_, _) async => const ScanFailed(1),
      outputRoot: Directory('/out-root'),
      createRunDir: fakeRunDir,
      preflight: noPreflight,
      discardRun: noDiscard,
    );
    await tester.pumpWidget(
      CodecensusApp(
        controller: controller,
        pickFolder: () async => null,
        scannerUsable: false,
      ),
    );
    expect(find.text('分析用のスキャナーを起動できません'), findsOneWidget);
    expect(find.textContaining('アプリを再インストールしてください'), findsOneWidget);
    expect(find.byType(FilledButton), findsNothing);
  });
}
