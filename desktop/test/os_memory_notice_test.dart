import 'package:codecensus_desktop/app_language.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';

import 'localized_support.dart';

final l10n = textsOf(AppLanguage.ja);

/// Opens the notes on the save location as [platform] and returns their
/// texts, resetting the override before the test's invariants run.
Future<Set<String>> saveLocationNotes(
  WidgetTester tester,
  TargetPlatform platform,
) async {
  useDefaultWindow(tester);
  debugDefaultTargetPlatformOverride = platform;
  try {
    await pumpApp(
      tester,
      fakeController(),
      unsavedLanguage(AppLanguage.ja),
      picked: '/data/in',
    );
    final dialog = await openInfo(tester, 'about-output');
    return textsIn(tester, dialog);
  } finally {
    debugDefaultTargetPlatformOverride = null;
  }
}

void main() {
  // The app's own promise ("記録せず") holds on each platform only because the
  // save-location note also says what the system's folder panel keeps outside
  // the app. It sits behind the info button next to the save location.
  testWidgets('macOS says the Go to Folder history is kept by macOS', (
    tester,
  ) async {
    final notes = await saveLocationNotes(tester, TargetPlatform.macOS);
    expect(notes, contains(l10n.osMemoryMac));
    expect(notes, isNot(contains(l10n.osMemoryWindows)));
    expect(l10n.osMemoryMac, contains('Command+Shift+G'));
    expect(l10n.osMemoryMac, contains('Finderの設定'));
  });

  testWidgets('Windows says the dialog may keep the last folder', (
    tester,
  ) async {
    final notes = await saveLocationNotes(tester, TargetPlatform.windows);
    expect(notes, contains(l10n.osMemoryWindows));
    expect(notes, isNot(contains(l10n.osMemoryMac)));
    expect(l10n.osMemoryWindows, contains('レジストリ'));
  });

  testWidgets('other systems say nothing about it', (tester) async {
    final notes = await saveLocationNotes(tester, TargetPlatform.linux);
    expect(notes, contains(l10n.outputRemains));
    expect(notes, isNot(contains(l10n.osMemoryMac)));
    expect(notes, isNot(contains(l10n.osMemoryWindows)));
  });

  testWidgets('the contents note names the public libraries in clear', (
    tester,
  ) async {
    useDefaultWindow(tester);
    await pumpApp(
      tester,
      fakeController(),
      unsavedLanguage(AppLanguage.ja),
      picked: '/data/in',
    );
    final dialog = await openInfo(tester, 'about-names');
    final notes = textsIn(tester, dialog);
    expect(notes, contains(l10n.privacyHashedClear));
    expect(l10n.privacyHashedClear, contains('公開されている一般的なライブラリの名前'));
    expect(l10n.privacyHashedClear, contains('ハッシュ化されずにそのまま'));
  });
}
