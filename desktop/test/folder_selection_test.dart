import 'dart:io';

import 'package:codecensus_desktop/l10n/app_localizations_ja.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:codecensus_desktop/ui/scan_screen.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

import 'support.dart';

final summary = loadSummary('mixed-small');
final l10n = AppLocalizationsJa();

/// The full path under the folder name on the setup screen.
Finder selectedPath(String path) => find.descendant(
  of: find.byKey(const ValueKey('drop-zone')),
  matching: find.text(path),
);

/// The text of the Text.rich under [key].
String richText(WidgetTester tester, Key key) => tester
    .widget<Text>(
      find.descendant(of: find.byKey(key), matching: find.byType(Text)),
    )
    .textSpan!
    .toPlainText();

Future<void> choose(WidgetTester tester) async {
  await tester.tap(find.text(l10n.chooseFolder));
  await tester.pump();
}

Future<void> start(WidgetTester tester) async {
  await tester.tap(find.text(l10n.startScan));
  await tester.pumpAndSettle();
}

ScanController controller({
  Preflight preflight = noPreflight,
  Directory? root,
}) => ScanController(
  runScan: (_, _) async => const ScanSucceeded('/out/codecensus-report.json'),
  outputRoot: root ?? Directory('/home/user/codecensus'),
  createRunDir: fakeRunDir,
  preflight: preflight,
  discardRun: noDiscard,
  readReport: (_) async => summary,
);

Future<void> pumpApp(
  WidgetTester tester,
  ScanController controller, {
  String? picked = '/data/顧客資料/案件 A (検証)',
  String? pickedOutput = '/elsewhere/reports',
}) => tester.pumpWidget(
  CodecensusApp(
    controller: controller,
    pickFolder: () async => picked,
    pickOutputFolder: () async => pickedOutput,
  ),
);

/// Sends what the `desktop_drop` plugin's native side sends on the plugin's
/// method channel.
Future<void> sendDropEvent(
  WidgetTester tester,
  String method,
  Object? arguments,
) => tester.binding.defaultBinaryMessenger.handlePlatformMessage(
  'desktop_drop',
  const StandardMethodCodec().encodeMethodCall(MethodCall(method, arguments)),
  (_) {},
);

/// Drags [paths] onto the window. The controller looks at the real file
/// system, which the widget tests' fake clock cannot await, so this waits in
/// real time until the controller has an answer.
Future<void> dropOnWindow(
  WidgetTester tester,
  ScanController c,
  List<String> paths, {
  bool macos = false,
}) async {
  await sendDropEvent(tester, 'entered', [100.0, 100.0]);
  // Windows sends the paths; macOS sends one map per item.
  await sendDropEvent(
    tester,
    macos ? 'performOperation_macos' : 'performOperation',
    macos
        ? [
            for (final path in paths)
              {
                'path': path,
                'isDirectory': Directory(path).existsSync(),
                'apple-bookmark': null,
                'fromPromise': false,
              },
          ]
        : paths,
  );
  await tester.runAsync(() async {
    for (var i = 0; i < 100; i++) {
      if (c.dropRefusal != null || c.state is! Idle) return;
      await Future<void>.delayed(const Duration(milliseconds: 10));
    }
  });
  await tester.pump();
}

void main() {
  testWidgets(
    'explains the hashed level with a fictional example, in Japanese',
    (tester) async {
      await pumpApp(tester, controller());
      expect(find.text(l10n.namesLabel), findsOneWidget);
      final text = richText(tester, const ValueKey('privacy-current'));
      expect(text, contains(l10n.levelHashedHint));
      expect(text, contains(l10n.privacyExamplePath));
      expect(text, contains(privacyExampleHashed));

      // The info dialog says what is replaced and what is kept.
      await tester.tap(find.byKey(const ValueKey('about-names')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('info-dialog')), findsOneWidget);
      expect(find.text(l10n.privacyContents), findsOneWidget);
      expect(find.text(l10n.privacyHashedLead), findsOneWidget);
      expect(find.text(l10n.privacyNotSaved), findsOneWidget);
      await tester.tap(find.text(l10n.closeDialog));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('info-dialog')), findsNothing);
    },
  );

  test('the example identifier has the shape of a real one', () {
    expect(privacyExampleHashed, matches(RegExp(r'^[0-9a-f]{16}$')));
  });

  testWidgets('states that analysis is local and nothing is sent', (
    tester,
  ) async {
    await pumpApp(tester, controller());
    expect(find.text(l10n.localOnlyNotice), findsOneWidget);
  });

  testWidgets('shows the output location and what stays on disk', (
    tester,
  ) async {
    await pumpApp(tester, controller(root: Directory('/home/user/codecensus')));
    expect(find.text(l10n.outputLocation), findsOneWidget);
    expect(
      tester.widget<Text>(find.byKey(const ValueKey('output-root'))).data,
      '/home/user/codecensus',
    );
    await tester.tap(find.byKey(const ValueKey('about-output')));
    await tester.pumpAndSettle();
    expect(find.text(l10n.outputNewFolder), findsOneWidget);
    expect(find.textContaining('レポートファイル2つ'), findsOneWidget);
    expect(find.textContaining('codecensus-report.html'), findsOneWidget);
    expect(find.textContaining('codecensus-report.json'), findsOneWidget);
    expect(find.textContaining('自動では削除しません'), findsOneWidget);
  });

  testWidgets('the output location can be changed before the scan', (
    tester,
  ) async {
    final c = controller();
    await pumpApp(tester, c);
    await tester.tap(find.byKey(const ValueKey('change-output')));
    await tester.pump();
    expect(c.outputRoot.path, '/elsewhere/reports');
    expect(
      tester.widget<Text>(find.byKey(const ValueKey('output-root'))).data,
      '/elsewhere/reports',
    );
  });

  testWidgets('the selected folder can be changed with the picker', (
    tester,
  ) async {
    final c = controller();
    var next = '/data/一つ目';
    await tester.pumpWidget(
      CodecensusApp(controller: c, pickFolder: () async => next),
    );
    await choose(tester);
    expect(selectedPath('/data/一つ目'), findsOneWidget);

    next = '/data/二つ目';
    await tester.tap(find.widgetWithText(FilledButton, l10n.changeFolder));
    await tester.pump();
    expect(selectedPath('/data/二つ目'), findsOneWidget);
    expect(selectedPath('/data/一つ目'), findsNothing);
  });

  group('drag and drop', () {
    late Directory temp;
    late Directory folder;

    setUp(() {
      temp = Directory.systemTemp.createTempSync('drop-ui-');
      folder = Directory(p.join(temp.path, '顧客資料', '案件 A (検証)'))
        ..createSync(recursive: true);
    });
    tearDown(() => temp.deleteSync(recursive: true));

    testWidgets('dropping a folder selects it and it can be changed', (
      tester,
    ) async {
      final c = controller();
      await pumpApp(tester, c, picked: '/data/選び直し');
      await dropOnWindow(tester, c, [folder.path]);
      expect(c.state, isA<FolderChosen>());
      expect(selectedPath(folder.path), findsOneWidget);

      await tester.tap(find.widgetWithText(FilledButton, l10n.changeFolder));
      await tester.pump();
      expect(selectedPath('/data/選び直し'), findsOneWidget);
      expect(selectedPath(folder.path), findsNothing);
    });

    testWidgets('the macOS drop message selects the folder as well', (
      tester,
    ) async {
      final c = controller();
      await pumpApp(tester, c);
      await dropOnWindow(tester, c, [folder.path], macos: true);
      expect((c.state as FolderChosen).folder.path, folder.path);
    });

    testWidgets('a dragged folder over the window shows where to drop', (
      tester,
    ) async {
      await pumpApp(tester, controller());
      expect(find.text(l10n.dropActive), findsNothing);
      await sendDropEvent(tester, 'entered', [100.0, 100.0]);
      await tester.pump();
      expect(find.text(l10n.dropActive), findsOneWidget);
      await sendDropEvent(tester, 'exited', null);
      await tester.pump();
      expect(find.text(l10n.dropActive), findsNothing);
    });

    testWidgets('a dropped file is refused with a short explanation', (
      tester,
    ) async {
      final c = controller();
      await pumpApp(tester, c);
      final file = File(p.join(temp.path, 'メモ.txt'))..writeAsStringSync('x');
      await dropOnWindow(tester, c, [file.path]);
      expect(c.state, isA<Idle>());
      expect(find.text('ファイルは分析できません。フォルダーを1つドロップしてください。'), findsOneWidget);
    });

    testWidgets('several folders are refused and the selection stays', (
      tester,
    ) async {
      final c = controller();
      await pumpApp(tester, c);
      await choose(tester);
      final other = Directory(p.join(temp.path, '別'))..createSync();
      await dropOnWindow(tester, c, [folder.path, other.path]);
      expect(find.text('複数の項目は同時に分析できません。1回に分析できるフォルダーは1つです。'), findsOneWidget);
      expect((c.state as FolderChosen).folder.path, '/data/顧客資料/案件 A (検証)');
    });
  });

  group('checks before the scan', () {
    testWidgets('an output inside the input is explained and recoverable', (
      tester,
    ) async {
      final c = controller(
        preflight: (_, root) async => root.path == '/elsewhere/reports'
            ? null
            : PreflightProblem.outputInsideInput,
      );
      await pumpApp(tester, c);
      await choose(tester);
      await start(tester);

      expect(c.state, isA<Refused>());
      expect(find.textContaining('保存先が、分析するフォルダーの中にあります'), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('problem-recovery')));
      await tester.pumpAndSettle();
      expect(c.state, isA<FolderChosen>());
      expect(find.byKey(const ValueKey('preflight-problem')), findsNothing);

      await start(tester);
      expect(c.state, isA<Succeeded>());
    });

    testWidgets('an unreadable input is explained before the scanner starts', (
      tester,
    ) async {
      var scans = 0;
      final c = ScanController(
        runScan: (_, _) async {
          scans++;
          return const ScanFailed(1);
        },
        outputRoot: Directory('/out-root'),
        createRunDir: fakeRunDir,
        preflight: (_, _) async => PreflightProblem.inputUnreadable,
        discardRun: noDiscard,
      );
      await pumpApp(tester, c);
      await choose(tester);
      await start(tester);

      expect(scans, 0);
      expect(find.textContaining('選んだフォルダーを読み取れません'), findsOneWidget);
      expect(find.byKey(const ValueKey('problem-recovery')), findsOneWidget);
    });

    testWidgets('an unwritable output offers the output picker', (
      tester,
    ) async {
      final c = controller(
        preflight: (_, _) async => PreflightProblem.outputNotWritable,
      );
      await pumpApp(tester, c);
      await choose(tester);
      await start(tester);
      expect(find.textContaining('保存先に書き込めません'), findsOneWidget);
      final recovery = tester.widget<FilledButton>(
        find.byKey(const ValueKey('problem-recovery')),
      );
      expect(recovery.child, isA<Text>());
      expect((recovery.child! as Text).data, '保存先を変更');
    });
  });
}
