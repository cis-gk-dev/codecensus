import 'dart:io';

import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show Size;
import 'package:flutter_test/flutter_test.dart';

import 'support.dart';

/// Pumps the app as [platform], with a window tall enough that the list builds
/// every step, and resets the override before the test's invariants run.
Future<void> onPlatform(
  WidgetTester tester,
  TargetPlatform platform,
  Future<void> Function() body,
) async {
  tester.view.physicalSize = const Size(900, 3000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  debugDefaultTargetPlatformOverride = platform;
  try {
    await tester.pumpWidget(
      CodecensusApp(
        controller: ScanController(
          runScan: (_, _) async => const ScanFailed(1),
          outputRoot: Directory('/out-root'),
          createRunDir: fakeRunDir,
          preflight: noPreflight,
          discardRun: noDiscard,
        ),
        pickFolder: () async => null,
      ),
    );
    await body();
  } finally {
    debugDefaultTargetPlatformOverride = null;
  }
}

/// The notes on what stays on disk sit behind the step 3 disclosure.
Future<void> openSavedFiles(WidgetTester tester) async {
  await tester.ensureVisible(find.text('保存したファイルについて'));
  await tester.pump();
  await tester.tap(find.text('保存したファイルについて'));
  await tester.pumpAndSettle();
}

void main() {
  // The app's own promise ("記録せず") holds on each platform only because the
  // screen also says what the system's folder panel keeps outside the app.
  testWidgets('macOS says the Go to Folder history is kept by macOS', (
    tester,
  ) async {
    await onPlatform(tester, TargetPlatform.macOS, () async {
      await openSavedFiles(tester);
      expect(find.textContaining('Command+Shift+G'), findsOneWidget);
      expect(find.textContaining('Finderの設定'), findsOneWidget);
      expect(find.textContaining('レジストリ'), findsNothing);
    });
  });

  testWidgets('Windows says the dialog may keep the last folder', (
    tester,
  ) async {
    await onPlatform(tester, TargetPlatform.windows, () async {
      await openSavedFiles(tester);
      expect(find.textContaining('レジストリ'), findsOneWidget);
      expect(find.textContaining('Command+Shift+G'), findsNothing);
    });
  });

  testWidgets('the contents note names the public libraries in clear', (
    tester,
  ) async {
    await onPlatform(tester, TargetPlatform.macOS, () async {
      // The notes open with the choice of level.
      await tester.ensureVisible(find.text('名前の扱いを変える（集計のみ／平文）'));
      await tester.pump();
      await tester.tap(find.text('名前の扱いを変える（集計のみ／平文）'));
      await tester.pumpAndSettle();
      expect(find.textContaining('公開されている一般的なライブラリの名前'), findsOneWidget);
      expect(find.textContaining('ハッシュ化されずにそのまま'), findsOneWidget);
    });
  });
}
