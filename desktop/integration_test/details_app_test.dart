// Drives the real app with the scanner bundled inside it to the details view
// and compares the tables with the report the CLI wrote for the same folder.
// The scanner salts its hashes per scan, so identifiers are not compared;
// row counts and counts of secrets are.
//
//   cargo build
//   cargo run -- scan fixtures/maven-springboot --out "$OUT"
//   flutter test integration_test/details_app_test.dart -d macos \
//     --dart-define=FIXTURE_DIR="$PWD/../fixtures/maven-springboot" \
//     --dart-define=CLI_REPORT="$OUT/codecensus-report.json"
//
// `--dart-define=DETAILS_DIR=<folder with a report>` runs the second test, which
// shows that folder's details at any privacy level (the app scans at `hashed`).
//
// `--dart-define=HOLD_SECONDS=60` keeps the window open and moves through the
// view in 10 second steps, so a screenshot tool can capture each step.
import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/l10n/app_localizations.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:codecensus_desktop/ui/details_view.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

const fixtureDir = String.fromEnvironment('FIXTURE_DIR');
const cliReport = String.fromEnvironment('CLI_REPORT');
const holdSeconds = int.fromEnvironment('HOLD_SECONDS');
const detailsDir = String.fromEnvironment('DETAILS_DIR');

Future<void> until(
  WidgetTester tester,
  bool Function() done,
  String what,
) async {
  final deadline = DateTime.now().add(const Duration(minutes: 2));
  while (!done()) {
    expect(DateTime.now().isBefore(deadline), isTrue, reason: what);
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 50)),
    );
    await tester.pump();
  }
}

String countOf(WidgetTester tester, String table) =>
    tester.widget<Text>(find.byKey(ValueKey('table-count:$table'))).data!;

Future<void> showStep(WidgetTester tester, Finder target, int seconds) async {
  await tester.ensureVisible(target);
  final end = DateTime.now().add(Duration(seconds: seconds));
  while (DateTime.now().isBefore(end)) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

final dialog = find.byKey(const ValueKey('details-dialog'));

/// The scroll view of the details dialog, which holds the report's tables.
Finder get dialogScrollable =>
    find.descendant(of: dialog, matching: find.byType(Scrollable)).first;

final ja = lookupAppLocalizations(const Locale('ja'));

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;

  testWidgets('details of a real scan match the CLI report', (tester) async {
    expect(fixtureDir, isNotEmpty, reason: 'pass --dart-define=FIXTURE_DIR');
    expect(cliReport, isNotEmpty, reason: 'pass --dart-define=CLI_REPORT');
    final cli =
        jsonDecode(File(cliReport).readAsStringSync()) as Map<String, Object?>;

    final scannerPath = bundledScannerPath(Platform.resolvedExecutable);
    final controller = ScanController(
      runScan: ScannerProcess(scannerPath).run,
      outputRoot: Directory.systemTemp.createTempSync('codecensus-it-'),
    );
    await tester.pumpWidget(
      CodecensusApp(controller: controller, pickFolder: () async => fixtureDir),
    );
    await tester.tap(find.text(ja.chooseFolder));
    await tester.pump();
    await tester.tap(find.text(ja.startScan));
    await tester.pump();
    await until(
      tester,
      () => controller.state is Succeeded || controller.state is Failed,
      'scan did not finish',
    );
    expect(controller.state, isA<Succeeded>());
    final outDir = (controller.state as Succeeded).outDir;
    final before = File('${outDir.path}/codecensus-report.json')
        .readAsBytesSync();

    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('show-details')));
    await tester.pumpAndSettle();
    await tester.tap(
      find.descendant(
        of: find.descendant(
          of: dialog,
          matching: find.byWidgetPredicate((w) => w is SegmentedButton),
        ),
        matching: find.text(ja.viewDetails),
      ),
    );
    await tester.pump();
    await until(
      tester,
      () => find.text('スキャンの情報').evaluate().isNotEmpty,
      'details did not load',
    );

    int length(Object? list) => (list as List).length;
    expect(
      countOf(tester, 'coverage'),
      '${length((cli['coverage'] as Map)['files'])}件',
    );
    expect(
      countOf(tester, 'dependencies'),
      '${length((cli['dependencies'] as Map)['dependencies'])}件',
    );
    expect(
      countOf(tester, 'runtimes'),
      '${length((cli['runtimes'] as Map)['targets'])}件',
    );
    final secrets = cli['secrets'] as Map<String, Object?>;
    expect(find.text('検出の合計: ${secrets['total']}件'), findsOneWidget);
    expect(find.textContaining('プライバシー設定: hashed'), findsWidgets);

    if (holdSeconds > 0) {
      final step = holdSeconds ~/ 6;
      await showStep(
        tester,
        find.byKey(const ValueKey('privacy-banner')),
        step,
      );
      await tester.dragUntilVisible(
        find.byKey(const ValueKey('table:coverage')),
        dialogScrollable,
        const Offset(0, -300),
      );
      await showStep(
        tester,
        find.byKey(const ValueKey('table:coverage')),
        step,
      );
      await tester.dragUntilVisible(
        find.byKey(const ValueKey('table:dependencies')),
        dialogScrollable,
        const Offset(0, -300),
      );
      await showStep(
        tester,
        find.byKey(const ValueKey('table:dependencies')),
        step,
      );
      tester
          .widget<TextField>(find.byKey(const ValueKey('search:dependencies')))
          .onChanged!('jackson');
      await showStep(
        tester,
        find.byKey(const ValueKey('search:dependencies')),
        step,
      );
      await showStep(tester, find.byKey(const ValueKey('secrets-total')), step);
      await showStep(
        tester,
        find.byKey(const ValueKey('details-open-report')),
        step,
      );
    }

    expect(
      File('${outDir.path}/codecensus-report.json').readAsBytesSync(),
      before,
      reason: 'reviewing must not change the report',
    );
  });

  testWidgets('details of a report folder, as the app draws them', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: const [
          AppLocalizations.delegate,
          GlobalMaterialLocalizations.delegate,
          GlobalWidgetsLocalizations.delegate,
          GlobalCupertinoLocalizations.delegate,
        ],
        locale: const Locale('ja'),
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(
          body: ListView(
            padding: const EdgeInsets.all(24),
            children: [
              DetailsView(
                outDir: Directory(detailsDir),
                openLocation: (_) async => true,
              ),
            ],
          ),
        ),
      ),
    );
    await until(
      tester,
      () => find.text('スキャンの情報').evaluate().isNotEmpty,
      'details did not load',
    );
    final step = holdSeconds ~/ 3;
    await showStep(tester, find.byKey(const ValueKey('privacy-banner')), step);
    await tester.dragUntilVisible(
      find.byKey(const ValueKey('table:coverage')),
      find.byType(Scrollable).first,
      const Offset(0, -300),
    );
    await showStep(tester, find.byKey(const ValueKey('table:coverage')), step);
    await tester.dragUntilVisible(
      find.byKey(const ValueKey('table:dependencies')),
      find.byType(Scrollable).first,
      const Offset(0, -300),
    );
    await showStep(
      tester,
      find.byKey(const ValueKey('table:dependencies')),
      step,
    );
  }, skip: detailsDir.isEmpty);
}
