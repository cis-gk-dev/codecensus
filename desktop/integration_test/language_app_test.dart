// Drives the real app (macOS window, bundled scanner, the real saved language
// file and the real menu bar) through the language switch in two launches. Run
// each phase in its own `flutter test` call, the first before the second:
//
//   flutter test integration_test/language_app_test.dart -d macos \
//     --dart-define=PHASE=switch --dart-define=FIXTURE_DIR="$PWD/../fixtures/mixed-small"
//   flutter test integration_test/language_app_test.dart -d macos \
//     --dart-define=PHASE=restart
//
// PHASE=switch: a first launch with no saved language shows Japanese, a scan
// finishes, switching to English keeps that result on screen without a second
// scanner, the saved file holds only the language, and the macOS menu follows.
// PHASE=restart: a new launch starts in English from the saved file, then
// switches back and leaves the machine as it was.
//
// With --dart-define=PAUSE_DIR=<folder>, each step writes a marker file there
// and waits three seconds, so a script can take a screenshot of the window.
import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/l10n/app_localizations.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

const phase = String.fromEnvironment('PHASE');
const fixtureDir = String.fromEnvironment('FIXTURE_DIR');
const pauseDir = String.fromEnvironment('PAUSE_DIR');

final ja = lookupAppLocalizations(const Locale('ja'));
final en = lookupAppLocalizations(const Locale('en'));

Future<void> step(WidgetTester tester, String name) async {
  await tester.pump();
  if (pauseDir.isEmpty) return;
  File(p.join(pauseDir, name)).writeAsStringSync('');
  await tester.runAsync(() => Future<void>.delayed(const Duration(seconds: 3)));
}

Future<void> until(WidgetTester tester, bool Function() done) async {
  final deadline = DateTime.now().add(const Duration(minutes: 2));
  while (!done()) {
    expect(DateTime.now().isBefore(deadline), isTrue, reason: 'timed out');
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 50)),
    );
    await tester.pump();
  }
}

Future<void> pumpUntilText(WidgetTester tester, String text) =>
    until(tester, () => find.text(text).evaluate().isNotEmpty);

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  late File saved;
  late File backup;

  setUp(() async {
    final support = await getApplicationSupportDirectory();
    saved = File(p.join(support.path, LanguageStore.fileName));
    backup = File('${saved.path}.bak');
  });

  Future<LanguageController> launchLanguage(WidgetTester tester) async {
    final language = (await tester.runAsync(loadLanguage))!;
    await tester.runAsync(language.applyNative);
    return language;
  }

  Future<void> pumpApp(
    WidgetTester tester,
    LanguageController language,
    ScanController controller,
    String folder,
  ) => tester.pumpWidget(
    CodecensusApp(
      controller: controller,
      language: language,
      pickFolder: () async => folder,
      openLocation: (_) async => true,
    ),
  );

  Future<List<String>> menuTitles(WidgetTester tester) async =>
      (await tester.runAsync(nativeMenuTitles))!;

  testWidgets('first launch, switch with a finished scan on screen', (
    tester,
  ) async {
    expect(fixtureDir, isNotEmpty, reason: 'pass --dart-define=FIXTURE_DIR');
    if (saved.existsSync()) saved.renameSync(backup.path);

    final language = await launchLanguage(tester);
    expect(language.value, AppLanguage.ja, reason: 'no saved language');
    expect(saved.existsSync(), isFalse, reason: 'launching saves nothing');

    var runs = 0;
    final scanner = ScannerProcess(
      bundledScannerPath(Platform.resolvedExecutable),
    );
    final work = Directory.systemTemp.createTempSync('codecensus-lang-it-');
    addTearDown(() => work.deleteSync(recursive: true));
    final controller = ScanController(
      runScan: (request, control) {
        runs++;
        return scanner.run(request, control);
      },
      outputRoot: Directory(p.join(work.path, 'reports')),
    );
    await pumpApp(tester, language, controller, fixtureDir);
    expect(find.text(ja.startScan), findsOneWidget);
    expect(find.text(ja.localOnlyNotice), findsOneWidget);
    expect(await menuTitles(tester), contains('コードセンサスを終了'));
    // macOS 13 and later rename the xib's "Preferences…" to "Settings…".
    expect(await menuTitles(tester), contains('設定…'));
    await step(tester, 'ja-idle');

    await tester.ensureVisible(find.text(ja.chooseFolder));
    await tester.pump();
    await tester.tap(find.text(ja.chooseFolder));
    await tester.pump();
    await tester.ensureVisible(find.text(ja.startScan));
    await tester.pump();
    await tester.ensureVisible(find.text(ja.startScan));
    await tester.pump();
    await tester.tap(find.text(ja.startScan));
    await until(tester, () => controller.state is Succeeded);
    await tester.pumpAndSettle();
    expect(find.text(ja.scanResult), findsOneWidget);
    expect(runs, 1);
    await step(tester, 'ja-result');
    final finished = controller.state;

    await tester.tap(find.text(AppLanguage.en.nativeName));
    await tester.pump();
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 300)),
    );
    await tester.pumpAndSettle();

    expect(find.text(en.scanResult), findsOneWidget);
    expect(find.text(ja.scanResult), findsNothing);
    expect(identical(controller.state, finished), isTrue);
    expect(runs, 1, reason: 'switching must not start the scanner');
    final menu = await menuTitles(tester);
    expect(menu, contains('Quit Codecensus'));
    expect(menu, isNot(contains('コードセンサスを終了')));
    expect(menu, isNot(contains('設定…')));
    expect(menu, anyOf(contains('Settings…'), contains('Preferences…')));
    expect(saved.readAsStringSync(), '{"language":"en"}');
    await step(tester, 'en-result');

    final toggle = find.text(en.viewDetails);
    await tester.scrollUntilVisible(
      toggle,
      300,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.tap(toggle);
    await pumpUntilText(tester, en.metaTitle);
    await step(tester, 'en-details');
  }, skip: phase != 'switch');

  testWidgets('a restart starts in the saved language', (tester) async {
    addTearDown(() {
      if (saved.existsSync()) saved.deleteSync();
      if (backup.existsSync()) backup.renameSync(saved.path);
    });
    expect(jsonDecode(saved.readAsStringSync()), {
      'language': 'en',
    }, reason: 'run PHASE=switch first');

    final language = await launchLanguage(tester);
    expect(language.value, AppLanguage.en);
    final work = Directory.systemTemp.createTempSync('codecensus-lang-it-');
    addTearDown(() => work.deleteSync(recursive: true));
    await pumpApp(
      tester,
      language,
      ScanController(
        runScan: ScannerProcess(bundledScannerPath(Platform.resolvedExecutable))
            .run,
        outputRoot: Directory(p.join(work.path, 'reports')),
      ),
      work.path,
    );
    expect(find.text(en.startScan), findsOneWidget);
    expect(find.text(ja.startScan), findsNothing);
    expect(await menuTitles(tester), contains('Quit Codecensus'));
    await step(tester, 'en-restart');

    await tester.tap(find.text(AppLanguage.ja.nativeName));
    await tester.pump();
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 300)),
    );
    await tester.pumpAndSettle();
    expect(find.text(ja.startScan), findsOneWidget);
    expect(await menuTitles(tester), contains('コードセンサスを終了'));
    expect(saved.readAsStringSync(), '{"language":"ja"}');
    await step(tester, 'ja-restart');
  }, skip: phase != 'restart');
}
