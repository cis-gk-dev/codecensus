// The 日本語 / English switch: Japanese on first launch, the choice saved and
// restored after a restart, nothing but the language on disk, and a language
// change that leaves the scan on screen untouched.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_progress.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

import 'details_support.dart';
import 'localized_support.dart';

final ja = textsOf(AppLanguage.ja);
final en = textsOf(AppLanguage.en);

Directory supportFolder() {
  final dir = Directory.systemTemp.createTempSync('language-store');
  addTearDown(() => dir.deleteSync(recursive: true));
  return dir;
}

/// Lets real file I/O finish. The save's continuations run in the test's fake
/// clock, so it alternates real waiting with pumping.
Future<void> settleIo(WidgetTester tester) async {
  for (var i = 0; i < 20; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 10)),
    );
    await tester.pump();
  }
}

/// What a real launch does: read the saved language, then draw the app.
Future<(LanguageController, List<AppLanguage>)> launch(
  WidgetTester tester,
  Directory support, {
  ScanController? controller,
  String? picked,
}) async {
  final nativeCalls = <AppLanguage>[];
  final language = (await tester.runAsync(
    () => loadLanguage(
      supportFolder: () async => support,
      onChanged: (l) async => nativeCalls.add(l),
    ),
  ))!;
  await pumpApp(
    tester,
    controller ?? fakeController(),
    language,
    picked: picked ?? '/data/案件 A',
  );
  return (language, nativeCalls);
}

Future<void> chooseLanguage(WidgetTester tester, AppLanguage language) async {
  await tester.tap(find.text(language.nativeName));
  await tester.pump();
  await settleIo(tester);
}

void main() {
  group('saved language', () {
    testWidgets('first launch is Japanese and writes nothing', (tester) async {
      useDefaultWindow(tester);
      final support = supportFolder();
      await launch(tester, support);
      expect(find.text(ja.startScan), findsOneWidget);
      expect(find.text(en.startScan), findsNothing);
      expect(support.listSync(), isEmpty);
    });

    testWidgets('switching to English shows English and saves only that', (
      tester,
    ) async {
      useDefaultWindow(tester);
      final support = supportFolder();
      final (language, nativeCalls) = await launch(tester, support);
      await chooseLanguage(tester, AppLanguage.en);

      expect(language.value, AppLanguage.en);
      expect(find.text(en.startScan), findsOneWidget);
      expect(find.text(ja.startScan), findsNothing);
      expect(nativeCalls, [AppLanguage.en]);
      expect(support.listSync().map((e) => p.basename(e.path)), [
        'language.json',
      ]);
      expect(
        File(p.join(support.path, 'language.json')).readAsStringSync(),
        '{"language":"en"}',
      );
    });

    testWidgets('a restart restores the saved language', (tester) async {
      useDefaultWindow(tester);
      final support = supportFolder();
      await launch(tester, support);
      await chooseLanguage(tester, AppLanguage.en);

      // The app quits and starts again: a fresh widget tree and controller.
      await tester.pumpWidget(const SizedBox());
      final (_, nativeCalls) = await launch(tester, support);
      expect(find.text(en.startScan), findsOneWidget);
      expect(find.text(ja.startScan), findsNothing);
      expect(find.text(en.chooseFolder), findsOneWidget);
      expect(nativeCalls, isEmpty, reason: 'applyNative runs from main()');

      await chooseLanguage(tester, AppLanguage.ja);
      await tester.pumpWidget(const SizedBox());
      await launch(tester, support);
      expect(find.text(ja.startScan), findsOneWidget);
    });

    testWidgets('the native menu is told the language at launch', (
      tester,
    ) async {
      final support = supportFolder();
      File(p.join(support.path, 'language.json'))
          .writeAsStringSync('{"language":"en"}');
      final (language, nativeCalls) = await launch(tester, support);
      await language.applyNative();
      expect(nativeCalls, [AppLanguage.en]);
    });

    for (final (name, content) in [
      ('not JSON', 'English'),
      ('an unknown code', '{"language":"fr"}'),
      ('the wrong shape', '["en"]'),
      ('no language', '{}'),
      ('empty', ''),
    ]) {
      testWidgets('a file that is $name starts in Japanese', (tester) async {
        useDefaultWindow(tester);
        final support = supportFolder();
        File(p.join(support.path, 'language.json')).writeAsStringSync(content);
        await launch(tester, support);
        expect(find.text(ja.startScan), findsOneWidget);
      });
    }

    testWidgets('a system with no support folder starts in Japanese', (
      tester,
    ) async {
      final language = (await tester.runAsync(
        () => loadLanguage(supportFolder: () async => throw StateError('none')),
      ))!;
      expect(language.value, AppLanguage.ja);
    });

    testWidgets('a language that cannot be saved still switches', (
      tester,
    ) async {
      useDefaultWindow(tester);
      final support = supportFolder();
      // A file where the folder should be, so saving cannot work.
      final blocked = File(p.join(support.path, 'blocked'))
        ..writeAsStringSync('');
      final language = LanguageController(
        store: LanguageStore.inSupportFolder(Directory(blocked.path)),
        onChanged: (_) async {},
      );
      await pumpApp(tester, fakeController(), language);
      await chooseLanguage(tester, AppLanguage.en);
      expect(find.text(en.startScan), findsOneWidget);
    });

    testWidgets('the file holds no path and no scan data', (tester) async {
      useDefaultWindow(tester);
      final support = supportFolder();
      const secretFolder = '/data/顧客資料/案件 A (検証)';
      final controller = fakeController(
        runScan: (_, _) async =>
            const ScanSucceeded('/out/codecensus-report.json'),
      );
      await launch(
        tester,
        support,
        controller: controller,
        picked: secretFolder,
      );
      await tester.tap(find.text(ja.chooseFolder));
      await tester.pump();
      expect(find.textContaining(secretFolder), findsOneWidget);
      await tester.ensureVisible(find.text(ja.startScan));
      await tester.pump();
      await tester.tap(find.text(ja.startScan));
      await tester.pumpAndSettle();
      await chooseLanguage(tester, AppLanguage.en);
      await chooseLanguage(tester, AppLanguage.ja);
      await chooseLanguage(tester, AppLanguage.en);

      final files = support.listSync(recursive: true).whereType<File>();
      expect(files.map((f) => p.basename(f.path)), ['language.json']);
      final text = files.single.readAsStringSync();
      expect(jsonDecode(text), {'language': 'en'});
      expect(text, isNot(contains('data')));
      expect(text, isNot(contains(secretFolder)));
      expect(text, isNot(contains(controller.outputRoot.path)));
    });
  });

  group('switching keeps the screen', () {
    testWidgets('the selected folder', (tester) async {
      useDefaultWindow(tester);
      const path = '/data/顧客資料/案件 A (検証)';
      final c = fakeController();
      final semantics = tester.ensureSemantics();
      await pumpApp(tester, c, unsavedLanguage(AppLanguage.ja), picked: path);
      await tester.tap(find.text(ja.chooseFolder));
      await tester.pump();
      final state = c.state;
      expect(
        find.bySemanticsLabel('${ja.selectedFolder}: $path'),
        findsOneWidget,
      );

      await chooseLanguage(tester, AppLanguage.en);
      expect(
        find.bySemanticsLabel('${en.selectedFolder}: $path'),
        findsOneWidget,
      );
      expect(identical(c.state, state), isTrue);
      await chooseLanguage(tester, AppLanguage.ja);
      expect(
        find.bySemanticsLabel('${ja.selectedFolder}: $path'),
        findsOneWidget,
      );
      semantics.dispose();
    });

    testWidgets('a running scan: progress, no second scanner, same result', (
      tester,
    ) async {
      useDefaultWindow(tester);
      var runs = 0;
      final done = Completer<ScanOutcome>();
      late ScanControl control;
      final c = fakeController(
        runScan: (_, ctl) {
          runs++;
          control = ctl;
          return done.future;
        },
      );
      await pumpApp(tester, c, unsavedLanguage(AppLanguage.ja));
      await chooseAndStart(tester, AppLanguage.ja, settle: false);
      control.reportProgress(const ProgressCounted(1234, 5678));
      await tester.pump();
      expect(find.text(ja.scanProgress(1234, 5678)), findsOneWidget);
      final state = c.state;

      await chooseLanguage(tester, AppLanguage.en);
      expect(find.text(en.scanning), findsOneWidget);
      expect(find.text(en.scanProgress(1234, 5678)), findsOneWidget);
      expect(find.text('1,234 / 5,678 files'), findsOneWidget);
      expect(identical(c.state, state), isTrue);
      expect(runs, 1);

      control.reportProgress(const ProgressCounted(2000, 5678));
      await tester.pump();
      expect(find.text(en.scanProgress(2000, 5678)), findsOneWidget);
      done.complete(const ScanSucceeded('/out/codecensus-report.json'));
      await tester.pumpAndSettle();
      expect(c.state, isA<Succeeded>());
      expect(find.text(en.doneTitle), findsOneWidget);
      expect(runs, 1);
    });

    testWidgets('a finished result, the details view and its scroll position', (
      tester,
    ) async {
      useDefaultWindow(tester);
      const name = 'maven-springboot-hashed';
      final outDir = outDirWith(detailsReportBytes(name));
      var runs = 0;
      var reads = 0;
      final c = fakeController(
        runScan: (_, _) async {
          runs++;
          return ScanSucceeded(p.join(outDir.path, reportJsonFileName));
        },
        readReport: (_) async {
          reads++;
          return ReportSummary.fromJson(detailsReportRaw(name));
        },
        runDir: outDir,
      );
      final language = unsavedLanguage(AppLanguage.ja);
      await pumpApp(tester, c, language, picked: '/data/project-a');
      await chooseAndStart(tester, AppLanguage.ja);
      final finished = c.state as Succeeded;

      // The switch is behind the dialog's barrier for a person, so the
      // language is set directly: the open dialog must keep its place.
      final dialog = await openDetails(tester);
      await showDetailsView(tester, dialog, ja);
      final scrollable = tester.state<ScrollableState>(
        find.descendant(of: dialog, matching: find.byType(Scrollable)).first,
      );
      scrollable.position.jumpTo(scrollable.position.pixels + 400);
      await tester.pump();
      final offset = scrollable.position.pixels;
      expect(offset, greaterThan(0));
      final startedBefore = (runs, reads);

      language.select(AppLanguage.en);
      await tester.pump();

      expect(identical(c.state, finished), isTrue, reason: 'same scan');
      expect((runs, reads), startedBefore, reason: 'no scan, no re-read');
      expect(find.byKey(const ValueKey('details-loading')), findsNothing);
      expect(dialog, findsOneWidget);
      expect(
        tester
            .state<ScrollableState>(
              find
                  .descendant(of: dialog, matching: find.byType(Scrollable))
                  .first,
            )
            .position
            .pixels,
        offset,
        reason: 'same scroll position',
      );
      // Still on the details view, now in English, and no summary showing.
      final seen = await scrollThrough(tester, AppLanguage.en, within: dialog);
      expect(seen, contains(en.metaTitle));
      expect(seen, contains(en.detailsTitle));
      expect(seen, isNot(contains(ja.metaTitle)));
      expect(find.text(en.languagesSectionTitle).hitTestable(), findsNothing);

      await tester.tap(find.byKey(const ValueKey('close-details')));
      await tester.pumpAndSettle();
      expect(find.text(en.doneTitle), findsOneWidget);
      await chooseLanguage(tester, AppLanguage.ja);
      expect(find.text(ja.doneTitle), findsOneWidget);
      expect(identical(c.state, finished), isTrue);
      expect((runs, reads), startedBefore);
    });

    testWidgets('a failure', (tester) async {
      useDefaultWindow(tester);
      final c = fakeController(runScan: (_, _) async => const ScanFailed(1));
      await pumpApp(tester, c, unsavedLanguage(AppLanguage.ja));
      await chooseAndStart(tester, AppLanguage.ja);
      final state = c.state;
      expect(find.text(ja.failureScanFailed), findsOneWidget);
      await chooseLanguage(tester, AppLanguage.en);
      expect(find.text(en.failureScanFailed), findsOneWidget);
      expect(identical(c.state, state), isTrue);
    });

    testWidgets('a refusal', (tester) async {
      useDefaultWindow(tester);
      final c = fakeController(
        preflight: (_, _) async => PreflightProblem.inputMissing,
      );
      await pumpApp(tester, c, unsavedLanguage(AppLanguage.ja));
      await chooseAndStart(tester, AppLanguage.ja);
      final state = c.state;
      expect(find.text(ja.problemInputMissing), findsOneWidget);
      await chooseLanguage(tester, AppLanguage.en);
      expect(find.text(en.problemInputMissing), findsOneWidget);
      expect(identical(c.state, state), isTrue);
    });
  });
}
