import 'dart:io';

import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/l10n/app_localizations.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/ui/result_view.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'details_support.dart' show pumpUntil;
import 'support.dart';

/// The texts of one language, straight from the generated class.
AppLocalizations textsOf(AppLanguage language) =>
    lookupAppLocalizations(language.locale);

/// The window the app opens at: 800 x 600 (`MainMenu.xib`).
void useDefaultWindow(WidgetTester tester) {
  tester.view.physicalSize = const Size(800, 600);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
}

/// A controller whose scans, checks and report reads are the given fakes.
ScanController fakeController({
  ScanRunner? runScan,
  Preflight preflight = noPreflight,
  ReportReader? readReport,
  Directory? runDir,
}) => ScanController(
  runScan: runScan ?? (_, _) async => const ScanFailed(1),
  outputRoot: Directory('/out-root'),
  createRunDir: runDir == null ? fakeRunDir : (_) async => runDir,
  preflight: preflight,
  discardRun: noDiscard,
  readReport: readReport ?? (_) async => loadSummary('mixed-small'),
);

LanguageController unsavedLanguage(AppLanguage initial) =>
    LanguageController(initial: initial, onChanged: (_) async {});

Future<void> pumpApp(
  WidgetTester tester,
  ScanController controller,
  LanguageController language, {
  String picked = '/data/案件 A',
  bool scannerUsable = true,
}) => tester.pumpWidget(
  CodecensusApp(
    controller: controller,
    language: language,
    pickFolder: () async => picked,
    openLocation: (_) async => true,
    scannerUsable: scannerUsable,
  ),
);

/// Chooses the folder and presses start, in [language].
Future<void> chooseAndStart(
  WidgetTester tester,
  AppLanguage language, {
  bool settle = true,
}) async {
  final l10n = textsOf(language);
  await tester.tap(find.text(l10n.chooseFolder));
  await tester.pump();
  await tester.ensureVisible(find.text(l10n.startScan));
  await tester.pump();
  await tester.tap(find.text(l10n.startScan));
  if (settle) {
    await tester.pumpAndSettle();
  } else {
    await tester.pump();
  }
}

/// Every string on screen: text, selectable text and text field hints.
List<String> screenText(WidgetTester tester) => [
  for (final w in tester.widgetList<RichText>(find.byType(RichText)))
    w.text.toPlainText(),
  for (final w in tester.widgetList<EditableText>(find.byType(EditableText)))
    w.controller.text,
  for (final w in tester.widgetList<TextField>(find.byType(TextField)))
    ?w.decoration?.hintText,
];

final _japanese = RegExp(r'[぀-ヿ㐀-鿿]');

/// Fails when an English screen shows Japanese other than the switch's name.
void expectNoJapanese(WidgetTester tester, AppLanguage language) {
  if (language != AppLanguage.en) return;
  for (final text in screenText(tester)) {
    if (text == AppLanguage.ja.nativeName) continue;
    expect(_japanese.hasMatch(text), isFalse, reason: 'Japanese left: $text');
  }
}

/// The page's own scroll view: the one `ScanScreen` centres each stage in.
/// It scrolls only when a stage is taller than the window.
Finder get pageScrollable => find.byType(Scrollable).first;

/// Taps the info button [key] and returns the open dialog.
Future<Finder> openInfo(WidgetTester tester, String key) async {
  await tester.tap(find.byKey(ValueKey(key)));
  await tester.pumpAndSettle();
  final dialog = find.byKey(const ValueKey('info-dialog'));
  expect(dialog, findsOneWidget);
  return dialog;
}

/// Presses the close button of the open info dialog.
Future<void> closeInfo(WidgetTester tester, AppLocalizations l10n) async {
  await tester.tap(
    find.descendant(
      of: find.byKey(const ValueKey('info-dialog')),
      matching: find.text(l10n.closeDialog),
    ),
  );
  await tester.pumpAndSettle();
  expect(find.byKey(const ValueKey('info-dialog')), findsNothing);
}

/// The texts inside [scope].
Set<String> textsIn(WidgetTester tester, Finder scope) => {
  for (final w in tester.widgetList<RichText>(
    find.descendant(of: scope, matching: find.byType(RichText)),
  ))
    w.text.toPlainText(),
};

/// Scrolls [within] (default: the page) to its end in steps, so every row is
/// laid out. Fails on the first layout exception (an overflow) and, for
/// English, on any Japanese text at any step. Returns every string seen on
/// the way.
Future<Set<String>> scrollThrough(
  WidgetTester tester,
  AppLanguage language, {
  Finder? within,
}) async {
  final seen = <String>{};
  final scrollable = within == null
      ? pageScrollable
      : find.descendant(of: within, matching: find.byType(Scrollable)).first;
  for (var i = 0; i < 300; i++) {
    expect(tester.takeException(), isNull, reason: 'at step $i');
    expectNoJapanese(tester, language);
    seen.addAll(screenText(tester));
    final position = tester.state<ScrollableState>(scrollable).position;
    if (position.pixels >= position.maxScrollExtent) break;
    position.jumpTo(position.pixels + 300);
    await tester.pump();
  }
  expect(tester.takeException(), isNull);
  return seen;
}

/// Opens the details dialog of the result and returns it.
Future<Finder> openDetails(WidgetTester tester) async {
  await tester.tap(find.byKey(const ValueKey('show-details')));
  await tester.pumpAndSettle();
  final dialog = find.byKey(const ValueKey('details-dialog'));
  expect(dialog, findsOneWidget);
  return dialog;
}

/// In the details dialog, switches from the summary to the details view.
Future<void> showDetailsView(
  WidgetTester tester,
  Finder dialog,
  AppLocalizations l10n,
) async {
  await tester.tap(
    find.descendant(
      of: find.descendant(of: dialog, matching: find.byType(ResultView)),
      matching: find.text(l10n.viewDetails),
    ),
  );
  await tester.pump();
  await pumpUntil(tester, find.text(l10n.metaTitle));
}

/// Picks [level] in the names setting.
Future<void> pickLevel(WidgetTester tester, Privacy level) async {
  await tester.tap(find.byKey(ValueKey('privacy-${level.cliValue}')));
  await tester.pumpAndSettle();
}

/// The level the names setting shows as selected.
Privacy selectedLevel(WidgetTester tester) => tester
    .widget<SegmentedButton<Privacy>>(
      find.byKey(const ValueKey('privacy-choice')),
    )
    .selected
    .single;

/// Presses start on the setup (the folder is already chosen).
Future<void> pressStart(WidgetTester tester, AppLocalizations l10n) async {
  await tester.ensureVisible(find.text(l10n.startScan));
  await tester.pump();
  await tester.tap(find.text(l10n.startScan));
  await tester.pumpAndSettle();
}
