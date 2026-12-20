// Drives the real app (macOS window, real fonts, bundled scanner) at 200% text
// and with the system's high-contrast setting on (#71), in both languages, on a
// scan of a folder whose path is over 200 characters of Japanese. At every
// step it checks that no text is cut off, writes a screenshot and the
// semantics tree, and, with --dart-define=PAUSE=true, waits so a script can
// read the window's accessibility tree from outside (tool/ax_dump.swift).
//
//   flutter test integration_test/accessibility_app_test.dart -d macos \
//     --dart-define=FIXTURE_DIR="$PWD/../fixtures/mixed-small" \
//     --dart-define=SHOT_DIR=/some/empty/folder [--dart-define=PAUSE=true]
//
// macOS has no system text-size setting, so the 200% is the test's override of
// the platform's text scale; the app reads it the way it would read a real one.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/l10n/app_localizations.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:path/path.dart' as p;

import '../test/a11y_support.dart';
import '../test/localized_support.dart' show screenText;

const fixtureDir = String.fromEnvironment('FIXTURE_DIR');
const shotDir = String.fromEnvironment('SHOT_DIR');
const pause = bool.fromEnvironment('PAUSE');

/// Writes the window's picture and semantics tree, and waits when a script is
/// reading the accessibility tree.
Future<void> record(WidgetTester tester, String name) async {
  await tester.pump();
  expect(tester.takeException(), isNull, reason: name);
  if (shotDir.isEmpty) return;
  final boundary =
      screenshotKey.currentContext!.findRenderObject()!
          as RenderRepaintBoundary;
  final image = await tester.runAsync(() => boundary.toImage());
  final bytes = await tester.runAsync(
    () => image!.toByteData(format: ui.ImageByteFormat.png),
  );
  File(p.join(shotDir, '$name.png'))
      .writeAsBytesSync(bytes!.buffer.asUint8List());
  final root =
      tester.binding.renderViews.first.owner?.semanticsOwner?.rootSemanticsNode;
  File(p.join(shotDir, '$name.semantics.txt'))
      .writeAsStringSync(root?.toStringDeep() ?? 'no semantics');
  File(p.join(shotDir, 'pid')).writeAsStringSync('$pid');
  if (pause) {
    File(p.join(shotDir, '$name.ready')).writeAsStringSync('');
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(seconds: 6)),
    );
  }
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

/// The folder panel shows the folder's name on its own line above the path, and
/// a folder name may be in any language, so it is as exempt as the path is.
void expectNoJapaneseOutsideFolder(WidgetTester tester, AppLanguage language) {
  if (language != AppLanguage.en) return;
  final japanese = RegExp(r'[\u3040-\u30ff\u3400-\u9fff]');
  for (final text in screenText(tester)) {
    if (text == AppLanguage.ja.nativeName) continue;
    expect(
      japanese.hasMatch(
        text
            .replaceAll(longJapanesePath, '')
            .replaceAll(p.basename(longJapanesePath), ''),
      ),
      isFalse,
      reason: 'Japanese left: $text',
    );
  }
}

/// [scrollThroughChecked] for the page, with [expectNoJapaneseOutsideFolder].
Future<void> scrollPageChecked(
  WidgetTester tester,
  AppLanguage language,
) async {
  final position = tester
      .state<ScrollableState>(find.byType(Scrollable).first)
      .position;
  position.jumpTo(0);
  await tester.pump();
  for (var i = 0; i < 300; i++) {
    expect(tester.takeException(), isNull, reason: 'page step $i');
    expectNoClippedText(tester, at: 'step $i');
    expectNoJapaneseOutsideFolder(tester, language);
    if (position.pixels >= position.maxScrollExtent) break;
    position.jumpTo(position.pixels + 300);
    await tester.pump();
  }
}

final details = find.byKey(const ValueKey('details-dialog'));

/// Scrolls the details dialog's own scroll view top to bottom, failing on cut
/// off text at every step. The page behind it has its own scroll view.
Future<void> scrollDialogChecked(
  WidgetTester tester,
  AppLanguage language,
) async {
  final scrollable = find
      .descendant(of: details, matching: find.byType(Scrollable))
      .first;
  final position = tester.state<ScrollableState>(scrollable).position;
  position.jumpTo(0);
  await tester.pump();
  for (var i = 0; i < 300; i++) {
    expect(tester.takeException(), isNull, reason: 'dialog step $i');
    expectNoClippedText(tester, at: 'in the details dialog, step $i');
    expectNoJapaneseOutsideFolder(tester, language);
    if (position.pixels >= position.maxScrollExtent) break;
    position.jumpTo(position.pixels + 300);
    await tester.pump();
  }
  position.jumpTo(0);
  await tester.pump();
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  for (final language in AppLanguage.values) {
    testWidgets('${language.name}: 200% text, high contrast, 200-character '
        'Japanese path', (tester) async {
      expect(fixtureDir, isNotEmpty, reason: 'pass --dart-define=FIXTURE_DIR');
      final l10n = lookupAppLocalizations(language.locale);
      tester.platformDispatcher.textScaleFactorTestValue = 2;
      tester.platformDispatcher.accessibilityFeaturesTestValue =
          const FakeAccessibilityFeatures(highContrast: true);
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      addTearDown(
        tester.platformDispatcher.clearAccessibilityFeaturesTestValue,
      );
      final handle = tester.ensureSemantics();

      // The folder to scan: the fixture copied under a path of 200+ Japanese
      // characters, on the real file system.
      final work = Directory.systemTemp.createTempSync('codecensus-a11y-');
      addTearDown(() => work.deleteSync(recursive: true));
      final longDir = Directory('${work.path}$longJapanesePath')
        ..createSync(recursive: true);
      final copy = await tester.runAsync(
        () => Process.run('cp', ['-R', '$fixtureDir/.', longDir.path]),
      );
      expect(copy!.exitCode, 0, reason: '${copy.stderr}');

      final scanner = ScannerProcess(
        bundledScannerPath(Platform.resolvedExecutable),
      );
      final controller = ScanController(
        runScan: scanner.run,
        outputRoot: Directory(p.join(work.path, 'reports')),
      );
      await tester.pumpWidget(
        RepaintBoundary(
          key: screenshotKey,
          child: CodecensusApp(
            controller: controller,
            language: LanguageController(
              initial: language,
              onChanged: (_) async {},
            ),
            pickFolder: () async => longDir.path,
            pickOutputFolder: () async => p.join(work.path, 'out'),
            openLocation: (_) async => true,
          ),
        ),
      );
      await tester.pumpAndSettle();
      expect(
        tester.platformDispatcher.textScaleFactor,
        2,
        reason: 'the text scale reached the app',
      );
      expect(
        MediaQuery.of(tester.element(find.text(l10n.chooseFolder)))
            .highContrast,
        isTrue,
      );
      // At 200% the stage is taller than the window and scrolls; reveal and
      // scrollThroughChecked reach everything and fail on cut-off text.
      await scrollPageChecked(tester, language);
      await scrollToTop(tester);
      await record(tester, '${language.name}-1-idle');

      await reveal(tester, find.text(l10n.chooseFolder));
      await tester.tap(find.text(l10n.chooseFolder));
      await tester.pump();
      expect(find.byKey(const ValueKey('selected-folder')), findsOneWidget);
      await scrollPageChecked(tester, language);
      await reveal(tester, find.byKey(const ValueKey('selected-folder')));
      await record(tester, '${language.name}-2-long-folder');

      await reveal(tester, find.text(l10n.startScan));
      await tester.tap(find.text(l10n.startScan));
      await until(tester, () => controller.state is Succeeded);
      await tester.pumpAndSettle();
      await scrollToTop(tester);
      expect(find.byKey(const ValueKey('done-view')), findsOneWidget);
      expect(find.text(l10n.doneTitle), findsOneWidget);
      await record(tester, '${language.name}-3-result');
      await scrollPageChecked(tester, language);

      // The full summary and the details open in a dialog.
      await scrollToTop(tester);
      await reveal(tester, find.byKey(const ValueKey('show-details')));
      await tester.tap(find.byKey(const ValueKey('show-details')));
      await tester.pumpAndSettle();
      await scrollDialogChecked(tester, language);
      final toggle = find.descendant(
        of: find.descendant(
          of: details,
          matching: find.byWidgetPredicate((w) => w is SegmentedButton),
        ),
        matching: find.text(l10n.viewDetails),
      );
      await tester.ensureVisible(toggle);
      await tester.tap(toggle);
      await tester.pump();
      await until(
        tester,
        () => find.text(l10n.metaTitle).evaluate().isNotEmpty,
      );
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.text(l10n.metaTitle));
      await tester.pump();
      await record(tester, '${language.name}-4-details');
      await scrollDialogChecked(tester, language);
      await tester.tap(find.byKey(const ValueKey('close-details')));
      await tester.pumpAndSettle();
      expect(details, findsNothing);
      handle.dispose();
    }, timeout: const Timeout(Duration(minutes: 5)));
  }
}
