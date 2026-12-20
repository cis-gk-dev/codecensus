import 'dart:io';

import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/l10n/app_localizations.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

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

/// Opens the page disclosure titled [title] (its rows are built only open).
Future<void> openDisclosure(WidgetTester tester, String title) async {
  await tester.ensureVisible(find.text(title));
  await tester.pump();
  await tester.tap(find.text(title));
  await tester.pumpAndSettle();
}

/// Jumps the screen's main list back to its top.
Future<void> scrollToTopOf(WidgetTester tester) async {
  tester
      .state<ScrollableState>(find.byType(Scrollable).first)
      .position
      .jumpTo(0);
  await tester.pump();
}

/// The caption Figure 1 carries at [level].
String figureCaption(AppLocalizations l10n, Privacy level) => switch (level) {
  Privacy.hashed => l10n.figureHashed,
  Privacy.aggregate => l10n.figureAggregate,
  Privacy.plain => l10n.figurePlain,
};

/// Scrolls the screen's main list to its end in steps, so every row is laid
/// out. Fails on the first layout exception (an overflow) and, for English,
/// on any Japanese text at any step. Returns every string seen on the way.
Future<Set<String>> scrollThrough(
  WidgetTester tester,
  AppLanguage language,
) async {
  final seen = <String>{};
  final scrollable = find.byType(Scrollable).first;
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
