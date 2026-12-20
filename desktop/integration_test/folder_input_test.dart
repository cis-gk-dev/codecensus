// Drives the real app (macOS window, bundled scanner) through steps 1 to 3 of
// the workflow: choosing the folder, the checks before the scan, and where the
// reports go. Run it like scan_test.dart:
//
//   flutter test integration_test/folder_input_test.dart -d macos \
//     --dart-define=FIXTURE_DIR="$PWD/../fixtures/mixed-small" \
//     --dart-define=CLI_REPORT="$OUT/codecensus-report.json"
//
// With --dart-define=PAUSE_DIR=<folder>, each step writes a marker file there
// and waits three seconds, so a script can take a screenshot of the window.
import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

const fixtureDir = String.fromEnvironment('FIXTURE_DIR');
const cliReport = String.fromEnvironment('CLI_REPORT');
const pauseDir = String.fromEnvironment('PAUSE_DIR');

const bundleId = 'jp.codecensus.codecensusDesktop';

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

Future<void> sendDrop(WidgetTester tester, List<String> paths) async {
  final messenger = tester.binding.defaultBinaryMessenger;
  Future<void> send(String method, Object? args) =>
      messenger.handlePlatformMessage(
        'desktop_drop',
        const StandardMethodCodec().encodeMethodCall(MethodCall(method, args)),
        (_) {},
      );
  await send('entered', [100.0, 100.0]);
  await send('performOperation_macos', [
    for (final path in paths)
      {
        'path': path,
        'isDirectory': Directory(path).existsSync(),
        'apple-bookmark': null,
        'fromPromise': false,
      },
  ]);
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  late Directory base;
  late Directory input;
  late Directory outputRoot;
  late String scannerPath;
  late ScanController controller;
  late String nextInput;
  late String nextOutput;

  setUp(() {
    expect(fixtureDir, isNotEmpty, reason: 'pass --dart-define=FIXTURE_DIR');
    expect(cliReport, isNotEmpty, reason: 'pass --dart-define=CLI_REPORT');
    scannerPath = bundledScannerPath(Platform.resolvedExecutable);
    base = Directory.systemTemp.createTempSync('codecensus-input-it-');
    input = Directory(p.join(base.path, '顧客資料', '案件 A (検証)'));
    copyTree(Directory(fixtureDir), input);
    outputRoot = Directory(p.join(base.path, 'reports'));
    controller = ScanController(
      runScan: ScannerProcess(scannerPath).run,
      outputRoot: outputRoot,
    );
    nextInput = input.path;
    nextOutput = outputRoot.path;
  });

  tearDown(() {
    if (!Platform.isWindows) {
      Process.runSync('chmod', ['-R', 'u+rwx', base.path]);
    }
    base.deleteSync(recursive: true);
  });

  Future<void> pumpApp(WidgetTester tester) => tester.pumpWidget(
    CodecensusApp(
      controller: controller,
      pickFolder: () async => nextInput,
      pickOutputFolder: () async => nextOutput,
    ),
  );

  List<String> runFolders() => outputRoot.existsSync()
      ? outputRoot.listSync().map((e) => p.basename(e.path)).toList()
      : <String>[];

  testWidgets('a folder named 顧客資料/案件 A (検証) scans to the CLI totals, '
      'twice, into two folders', (tester) async {
    await pumpApp(tester);
    await step(tester, '01-idle');

    await tester.ensureVisible(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    expect(find.textContaining('案件 A (検証)'), findsOneWidget);
    await step(tester, '02-selected');

    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();
    await until(tester, () => controller.state is! Scanning);
    expect(controller.state, isA<Succeeded>());
    final first = controller.state as Succeeded;
    final cli = ReportSummary.fromJson(
      jsonDecode(File(cliReport).readAsStringSync()),
    );
    expect(first.summary.filesTotal, cli.filesTotal);
    expect(first.summary.languages, cli.languages);
    expect(first.summary.inventoryTotals, cli.inventoryTotals);
    expect(p.dirname(first.outDir.path), outputRoot.path);
    expect(p.basename(first.outDir.path), isNot(contains('顧客')));
    await step(tester, '03-first-result');

    final firstBytes = File(p.join(first.outDir.path, reportJsonFileName))
        .readAsBytesSync();
    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();
    await until(tester, () => controller.state is! Scanning);
    final second = controller.state as Succeeded;
    expect(second.outDir.path, isNot(first.outDir.path));
    expect(runFolders(), hasLength(2));
    expect(
      File(p.join(first.outDir.path, reportJsonFileName)).readAsBytesSync(),
      firstBytes,
    );
    await step(tester, '04-second-result');
  });

  test('the default output root is a folder the user can open', () async {
    final root = await defaultOutputRoot();
    expect(p.basename(root.path), 'codecensus');
    expect(
      p.basename(p.dirname(root.path)),
      Platform.isMacOS ? 'Downloads' : 'Documents',
    );
    // Not the sandbox container (Release) or the temp folder.
    expect(root.path, isNot(contains('Containers')));
    expect(root.path, isNot(startsWith(Directory.systemTemp.path)));
  });

  testWidgets('a dropped folder is selected, a dropped file is refused', (
    tester,
  ) async {
    await pumpApp(tester);
    await sendDrop(tester, [input.path]);
    await until(tester, () => controller.state is FolderChosen);
    expect(find.textContaining('案件 A (検証)'), findsOneWidget);
    await step(tester, '05-dropped');

    final file = File(p.join(base.path, 'メモ.txt'))..writeAsStringSync('x');
    await sendDrop(tester, [file.path]);
    await until(tester, () => controller.dropRefusal != null);
    expect(find.byKey(const ValueKey('drop-refused')), findsOneWidget);
    expect((controller.state as FolderChosen).folder.path, input.path);
    await step(tester, '06-file-refused');
  });

  testWidgets('an output location inside the folder is refused, then fixed', (
    tester,
  ) async {
    nextOutput = p.join(input.path, 'reports');
    await pumpApp(tester);
    await tester.ensureVisible(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.scrollUntilVisible(
      find.text('保存先を変更'),
      200,
      scrollable: find.byType(Scrollable).first,
    );
    // Clear of the always-visible bar at the bottom.
    await tester.drag(find.byType(Scrollable).first, const Offset(0, -150));
    await tester.pump();
    await tester.ensureVisible(find.text('保存先を変更'));
    await tester.pump();
    await tester.tap(find.text('保存先を変更'));
    await tester.pump();
    expect(controller.outputRoot.path, nextOutput);

    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();
    await until(tester, () => controller.state is! Scanning);
    expect(
      (controller.state as Refused).problem,
      PreflightProblem.outputInsideInput,
    );
    expect(Directory(nextOutput).existsSync(), isFalse);
    await step(tester, '07-output-inside-refused');

    nextOutput = outputRoot.path;
    await tester.ensureVisible(find.byKey(const ValueKey('problem-recovery')));
    await tester.pump();
    await tester.tap(find.byKey(const ValueKey('problem-recovery')));
    await tester.pump();
    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();
    await until(tester, () => controller.state is! Scanning);
    expect(controller.state, isA<Succeeded>());
    await step(tester, '08-after-recovery');
  });

  testWidgets('an unwritable output and a missing input are refused first', (
    tester,
  ) async {
    outputRoot.createSync();
    Process.runSync('chmod', ['555', outputRoot.path]);
    await pumpApp(tester);
    await tester.ensureVisible(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();
    await until(tester, () => controller.state is! Scanning);
    expect(
      (controller.state as Refused).problem,
      PreflightProblem.outputNotWritable,
    );
    expect(runFolders(), isEmpty);
    await step(tester, '09-output-unwritable');

    nextInput = p.join(base.path, 'gone');
    // With a folder chosen, the button reads 変更 (change).
    await tester.ensureVisible(find.text('変更'));
    await tester.pump();
    await tester.tap(find.text('変更'));
    await tester.pump();
    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();
    await until(tester, () => controller.state is! Scanning);
    expect(
      (controller.state as Refused).problem,
      PreflightProblem.inputMissing,
    );
    await step(tester, '10-input-missing');
  });

  testWidgets('after a scan, no file the app writes names the folder', (
    tester,
  ) async {
    await pumpApp(tester);
    await tester.ensureVisible(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.tap(find.text('分析するフォルダーを選択'));
    await tester.pump();
    await tester.ensureVisible(find.text('分析を開始'));
    await tester.pump();
    await tester.tap(find.text('分析を開始'));
    await tester.pump();
    await until(tester, () => controller.state is! Scanning);
    expect(controller.state, isA<Succeeded>());
    final outDir = (controller.state as Succeeded).outDir;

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
    final needles = [
      input.path,
      '案件 A (検証)',
      Uri.encodeFull(input.path),
      Uri.encodeComponent('案件 A (検証)'),
    ].map(utf8.encode).toList();
    final hits = <String>[];
    for (final place in places) {
      final entries = FileSystemEntity.isDirectorySync(place)
          ? Directory(place)
                .listSync(recursive: true, followLinks: false)
                .whereType<File>()
                .map((f) => f.path)
          : [if (File(place).existsSync()) place];
      for (final path in entries) {
        final bytes = File(path).readAsBytesSync();
        if (needles.any((n) => _contains(bytes, n))) hits.add(path);
      }
    }
    expect(hits, isEmpty, reason: 'files that name the selected folder');
    // The run folder is where the path may appear, and only there.
    expect(outDir.existsSync(), isTrue);
  });
}

bool _contains(List<int> haystack, List<int> needle) {
  outer:
  for (var i = 0; i + needle.length <= haystack.length; i++) {
    for (var j = 0; j < needle.length; j++) {
      if (haystack[i + j] != needle[j]) continue outer;
    }
    return true;
  }
  return false;
}
