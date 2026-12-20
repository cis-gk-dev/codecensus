// Drives the real app (macOS window, the scanner bundled inside it) through
// scans at all three privacy levels and holds the result against the CLI and
// against the privacy layer's rules (#9). Run it like the other files, on a
// fixture whose paths and names are known (fixtures/maven-springboot):
//
//   cargo build
//   flutter test integration_test/privacy_test.dart -d macos \
//     --dart-define=FIXTURE_DIR="$PWD/../fixtures/maven-springboot"
//
// With --dart-define=PAUSE_DIR=<folder>, each step writes a marker file there
// and waits three seconds, so a script can take a screenshot of the window.
//
// The fixture is copied to `<temp>/顧客資料/案件 A (検証)` first, so the
// absolute path has names of its own, and every file the app may write to is
// searched for the identifiers the plain report holds.
import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

const fixtureDir = String.fromEnvironment('FIXTURE_DIR');
const pauseDir = String.fromEnvironment('PAUSE_DIR');
const bundleId = 'jp.codecensus.codecensusDesktop';

final hex16 = RegExp(r'[0-9a-f]{16}');

void copyTree(Directory from, Directory to) {
  to.createSync(recursive: true);
  for (final e in from.listSync(followLinks: false)) {
    final target = p.join(to.path, p.basename(e.path));
    if (e is Directory) {
      copyTree(e, Directory(target));
    } else if (e is File) {
      e.copySync(target);
    }
  }
}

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

/// A report with the two fields that change from run to run removed, in the
/// scanner's own text form (the HTML embeds the same JSON).
String withoutRunFields(String text) => text
    .replaceAll(RegExp(r'"generated_at": "[^"]*"'), '"generated_at": "-"')
    .replaceAll(RegExp(r'"duration_ms": \d+'), '"duration_ms": 0');

/// `hashed` codes depend on the scan's random salt, so two scans can order
/// their lists differently and differ in every code. What stays equal: the
/// text with each code replaced by one token, as a set of lines, and how
/// often each code is used.
List<String> codeShape(String text) {
  final lines = withoutRunFields(text)
      .split('\n')
      .map((l) => l.replaceAll(hex16, 'H'))
      .toList();
  return lines..sort();
}

List<int> codeUseCounts(String text) {
  final counts = <String, int>{};
  for (final m in hex16.allMatches(text)) {
    counts.update(m.group(0)!, (n) => n + 1, ifAbsent: () => 1);
  }
  return counts.values.toList()..sort();
}

bool containsText(List<int> haystack, String needle) {
  final n = utf8.encode(needle);
  outer:
  for (var i = 0; i + n.length <= haystack.length; i++) {
    for (var j = 0; j < n.length; j++) {
      if (haystack[i + j] != n[j]) continue outer;
    }
    return true;
  }
  return false;
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  late Directory base;
  late Directory input;
  late Directory outputRoot;
  late String scannerPath;
  late ScanController controller;

  setUp(() {
    expect(fixtureDir, isNotEmpty, reason: 'pass --dart-define=FIXTURE_DIR');
    scannerPath = bundledScannerPath(Platform.resolvedExecutable);
    base = Directory.systemTemp.createTempSync('codecensus-privacy-it-');
    input = Directory(p.join(base.path, '顧客資料', '案件 A (検証)'));
    copyTree(Directory(fixtureDir), input);
    outputRoot = Directory(p.join(base.path, 'reports'));
    controller = ScanController(
      runScan: ScannerProcess(scannerPath).run,
      outputRoot: outputRoot,
    );
  });

  tearDown(() => base.deleteSync(recursive: true));

  Future<void> pumpApp(WidgetTester tester) => tester.pumpWidget(
    CodecensusApp(controller: controller, pickFolder: () async => input.path),
  );

  List<String> runFolders() => outputRoot.existsSync()
      ? outputRoot.listSync().map((e) => p.basename(e.path)).toList()
      : <String>[];

  /// Builds [finder]'s widget (the list builds lazily) and brings it into
  /// the window.
  Future<void> reveal(WidgetTester tester, Finder finder) async {
    await tester.scrollUntilVisible(
      finder,
      200,
      scrollable: find.byType(Scrollable).first,
    );
    await tester.ensureVisible(finder);
    await tester.pumpAndSettle();
  }

  Future<void> choose(WidgetTester tester, Privacy level) async {
    final radio = find.byKey(ValueKey('privacy-${level.cliValue}'));
    if (radio.evaluate().isEmpty) {
      await reveal(tester, find.text('名前の扱いを変える（集計のみ／平文）'));
      await tester.tap(find.text('名前の扱いを変える（集計のみ／平文）'));
      await tester.pumpAndSettle();
    }
    await reveal(tester, radio);
    await tester.tap(radio);
    await tester.pump();
  }

  /// The review screen names the level of the report it shows.
  Future<void> expectBanner(WidgetTester tester, String level) async {
    final banner = find.byKey(const ValueKey('result-privacy-banner'));
    await tester.scrollUntilVisible(
      banner,
      -200,
      scrollable: find.byType(Scrollable).first,
    );
    expect(
      find.descendant(of: banner, matching: find.text('プライバシー設定: $level')),
      findsOneWidget,
    );
  }

  /// What the CLI writes at [level] for the same folder, from the same
  /// scanner binary the app bundles.
  Future<Directory> cli(Privacy level) async {
    final out = Directory(p.join(base.path, 'cli-${level.cliValue}'));
    final result = await Process.run(scannerPath, [
      'scan',
      input.path,
      '--out',
      out.path,
      '--privacy',
      level.cliValue,
      if (level == Privacy.plain) '--confirm-plain',
    ]);
    expect(result.exitCode, anyOf(0, 3), reason: '${result.stderr}');
    return out;
  }

  String read(Directory dir, String name) =>
      File(p.join(dir.path, name)).readAsStringSync();

  /// Every identifier of a plain report: the scanned folder's own name, each
  /// path and each of its segments, and the names of in-house libraries.
  Set<String> identifiersOf(String plainJson) {
    final report = jsonDecode(plainJson) as Map<String, Object?>;
    final ids = <String>{};
    for (final root in ((report['inventory']! as Map)['roots']! as List)) {
      ids.add(root as String);
    }
    for (final file in ((report['coverage']! as Map)['files']! as List)) {
      final id = (file as Map)['id']! as String;
      ids.add(id);
      ids.addAll(p.posix.split(id));
    }
    for (final d
        in ((report['dependencies']! as Map)['dependencies']! as List)) {
      final c = (d as Map)['coordinate']! as Map;
      if (c['visibility'] != 'public') {
        ids.addAll([
          if (c['namespace'] case final String n) n,
          if (c['name'] case final String n) n,
        ]);
      }
    }
    // Words every Java or Maven tree has; they say nothing about this one.
    ids.removeAll(['src', 'main', 'java', 'com', '.mvn']);
    expect(ids, contains('OrderController.java'), reason: 'known fixture');
    return ids;
  }

  Future<void> scan(WidgetTester tester) async {
    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();
  }

  testWidgets('three scans at three levels: each report is the CLI\'s, '
      'follows #9 and leaves the app\'s logs clean', (tester) async {
    final printed = <String>[];
    final oldDebugPrint = debugPrint;
    debugPrint = (message, {wrapWidth}) {
      printed.add(message ?? '');
      oldDebugPrint(message, wrapWidth: wrapWidth);
    };
    addTearDown(() => debugPrint = oldDebugPrint);

    await pumpApp(tester);
    await tester.ensureVisible(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await step(tester, '01-folder-chosen');

    final appRuns = <Privacy, Directory>{};
    final stderrLines = <String>[];

    // aggregate, chosen under the collapsed advanced settings
    expect(find.byKey(const ValueKey('privacy-aggregate')), findsNothing);
    await choose(tester, Privacy.aggregate);
    await step(tester, '02-aggregate-selected');
    await scan(tester);
    await until(tester, () => controller.state is! Scanning);
    expect(controller.state, isA<Succeeded>());
    var done = controller.state as Succeeded;
    appRuns[Privacy.aggregate] = done.outDir;
    stderrLines.addAll(done.stderrTail);
    await tester.pumpAndSettle();
    await expectBanner(tester, 'aggregate');
    await step(tester, '03-aggregate-result');

    // the next scan is hashed without anyone choosing it
    expect(controller.privacy, Privacy.hashed);
    await scan(tester);
    await until(tester, () => controller.state is! Scanning);
    done = controller.state as Succeeded;
    appRuns[Privacy.hashed] = done.outDir;
    stderrLines.addAll(done.stderrTail);
    await tester.pumpAndSettle();
    await expectBanner(tester, 'hashed');

    // plain asks first
    await choose(tester, Privacy.plain);
    await scan(tester);
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('plain-confirmation')), findsOneWidget);
    final runsBeforeConfirm = runFolders().length;
    await step(tester, '04-plain-confirmation');
    await tester.tap(find.text('平文で分析する'));
    await tester.pump();
    await until(tester, () => controller.state is! Scanning);
    done = controller.state as Succeeded;
    expect(runFolders().length, runsBeforeConfirm + 1);
    appRuns[Privacy.plain] = done.outDir;
    stderrLines.addAll(done.stderrTail);
    await tester.pumpAndSettle();
    await expectBanner(tester, 'plain');
    await step(tester, '05-plain-result');
    expect(controller.privacy, Privacy.hashed, reason: 'the next scan');

    // each file the app wrote is the CLI's, level by level
    final cliRuns = {for (final l in Privacy.values) l: await cli(l)};
    for (final level in Privacy.values) {
      for (final name in [reportJsonFileName, reportHtmlFileName]) {
        final app = read(appRuns[level]!, name);
        final reference = read(cliRuns[level]!, name);
        if (level == Privacy.hashed) {
          expect(codeShape(app), codeShape(reference), reason: '$level $name');
          expect(
            codeUseCounts(app),
            codeUseCounts(reference),
            reason: '$level $name',
          );
        } else {
          expect(
            withoutRunFields(app),
            withoutRunFields(reference),
            reason: '$level $name',
          );
        }
      }
      expect(
        jsonDecode(
          read(appRuns[level]!, reportJsonFileName),
        )['meta']['privacy'],
        level.cliValue,
      );
    }

    // #9's rules, on the files the app made
    final identifiers = identifiersOf(
      read(appRuns[Privacy.plain]!, reportJsonFileName),
    );
    expect(identifiers.length, greaterThan(10));
    final absolute = [input.path, '顧客資料', p.basename(base.path)];
    for (final level in Privacy.values) {
      for (final name in [reportJsonFileName, reportHtmlFileName]) {
        final text = read(appRuns[level]!, name);
        final bytes = utf8.encode(text);
        for (final id in absolute) {
          expect(containsText(bytes, id), isFalse, reason: '$level $name: $id');
        }
        if (level == Privacy.plain) {
          for (final id in identifiers) {
            expect(containsText(bytes, id), isTrue, reason: 'plain: $id');
          }
        } else {
          // A bare lowercase word ('bom', 'core', 'service') is also a word
          // of the report's own vocabulary, so only the rest can leak.
          final leaked = identifiers
              .where((id) => !RegExp(r'^[a-z]+$').hasMatch(id))
              .where((id) => containsText(bytes, id));
          expect(leaked, isEmpty, reason: '${level.cliValue} $name leaks');
        }
      }
    }
    final aggregateJson = read(appRuns[Privacy.aggregate]!, reportJsonFileName);
    expect(hex16.hasMatch(aggregateJson), isFalse, reason: 'no codes at all');
    final hashedJson = read(appRuns[Privacy.hashed]!, reportJsonFileName);
    expect(
      ((jsonDecode(hashedJson)['coverage']['files']) as List).every(
        (f) => hex16.hasMatch((f as Map)['id'] as String),
      ),
      isTrue,
    );

    // the app's logs and the files it keeps hold none of the identifiers
    final home = Platform.environment['HOME']!;
    final places = <String>[
      (await getApplicationSupportDirectory()).path,
      (await getApplicationCacheDirectory()).path,
      p.join(home, 'Library', 'Preferences', '$bundleId.plist'),
      p.join(
        home,
        'Library',
        'Saved Application State',
        '$bundleId.savedState',
      ),
      p.join(home, 'Library', 'Application Support', bundleId),
      p.join(home, 'Library', 'Caches', bundleId),
    ];
    for (final place in places) {
      final files = FileSystemEntity.isDirectorySync(place)
          ? Directory(place)
                .listSync(recursive: true, followLinks: false)
                .whereType<File>()
          : [if (File(place).existsSync()) File(place)];
      for (final f in files) {
        final bytes = f.readAsBytesSync();
        for (final id in identifiers) {
          expect(containsText(bytes, id), isFalse, reason: '${f.path}: $id');
        }
      }
    }
    final logText = [...printed, ...stderrLines].join('\n');
    for (final id in identifiers) {
      expect(logText, isNot(contains(id)), reason: 'log holds $id');
    }
    // The scanner's own line names the output folder, which sits under the
    // temp folder; the scanned folder's path is what must not appear.
    for (final id in [input.path, '顧客資料']) {
      expect(logText, isNot(contains(id)), reason: 'log holds $id');
    }
  });

  testWidgets('cancelling the plain confirmation starts no scan and leaves no '
      'output folder', (tester) async {
    await pumpApp(tester);
    await tester.ensureVisible(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await choose(tester, Privacy.plain);
    await scan(tester);
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('plain-confirmation')), findsOneWidget);
    await tester.tap(find.text('キャンセル'));
    await tester.pumpAndSettle();
    expect(controller.state, isA<FolderChosen>());
    expect(controller.privacy, Privacy.hashed);
    expect(outputRoot.existsSync(), isFalse);
    expect(
      Process.runSync('pgrep', ['-f', scannerPath]).stdout.toString().trim(),
      isEmpty,
      reason: 'no scanner started',
    );
    await step(tester, '06-plain-cancelled');
  });
}
