// Drives the real app with the scanner bundled inside it and compares what
// the screen shows with a report the CLI wrote for the same folder.
//
//   cargo build
//   cargo run -- scan fixtures/mixed-small --out "$OUT"
//   flutter test integration_test -d macos \
//     --dart-define=FIXTURE_DIR="$PWD/../fixtures/mixed-small" \
//     --dart-define=CLI_REPORT="$OUT/codecensus-report.json"
import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

const fixtureDir = String.fromEnvironment('FIXTURE_DIR');
const cliReport = String.fromEnvironment('CLI_REPORT');

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('bundled scanner shows the same totals as the CLI', (
    tester,
  ) async {
    expect(fixtureDir, isNotEmpty, reason: 'pass --dart-define=FIXTURE_DIR');
    expect(cliReport, isNotEmpty, reason: 'pass --dart-define=CLI_REPORT');

    final scannerPath = bundledScannerPath(Platform.resolvedExecutable);
    expect(File(scannerPath).existsSync(), isTrue, reason: scannerPath);

    final controller = ScanController(
      runScan: ScannerProcess(scannerPath).run,
      newOutDir: () => Directory.systemTemp.createTemp('codecensus-it-'),
    );
    await tester.pumpWidget(
      CodecensusApp(controller: controller, pickFolder: () async => fixtureDir),
    );

    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();

    final deadline = DateTime.now().add(const Duration(minutes: 2));
    while (controller.state is! Succeeded && controller.state is! Failed) {
      expect(DateTime.now().isBefore(deadline), isTrue, reason: 'timed out');
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 100)),
      );
      await tester.pump();
    }
    expect(controller.state, isA<Succeeded>());

    final cli = ReportSummary.fromJson(
      jsonDecode(File(cliReport).readAsStringSync()),
    );
    final shown = (controller.state as Succeeded).summary;
    expect(shown.filesTotal, cli.filesTotal);
    expect(shown.inventoryTotals, cli.inventoryTotals);
    expect(shown.privacy, cli.privacy);
    expect(shown.collectorVersion, cli.collectorVersion);
    expect(shown.schemaVersion, cli.schemaVersion);

    final totals = cli.inventoryTotals;
    for (final text in [
      'スキャナーのバージョン: ${cli.collectorVersion}',
      'レポート形式のバージョン: ${cli.schemaVersion}',
      'プライバシー設定: ${cli.privacy.cliValue}',
      'ファイル総数: ${cli.filesTotal}',
      '集計したファイル数: ${totals.files}',
      'コードの行数: ${totals.code}',
      'コメントの行数: ${totals.comments}',
      '空白の行数: ${totals.blanks}',
    ]) {
      expect(find.text(text), findsOneWidget);
    }
  });
}
