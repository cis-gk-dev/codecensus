// Shared pieces of the accessibility tests (#71): the screens, the platform
// accessibility settings, and the checks that go beyond "no overflow
// exception". The widget tests render with the Ahem test font, so a width
// pass here is a pass for any font with narrower glyphs; the real glyph
// metrics are checked on the real app (see docs/desktop-accessibility.md).
import 'dart:async';
import 'dart:convert';
import 'dart:io' as io;
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/main.dart';
import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_progress.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

import 'details_support.dart';
import 'localized_support.dart';
import 'support.dart';

/// A folder path of more than 200 characters, all of it Japanese except the
/// separators and the home folder: the case a customer's shared drive makes.
final longJapanesePath = () {
  const segments = [
    '顧客資料',
    '株式会社サンプル商事',
    '基幹システム刷新プロジェクト',
    '二〇二六年度',
    '受託開発案件',
    'ソースコード一式',
    '提出用',
    '最終版',
    '確認済み',
    '納品物',
    '旧システム',
    '移行元データ',
  ];
  return '/Users/担当者/${[...segments, ...segments, ...segments].join('/')}';
}();

/// The scale and contrast the operating system reports.
void useAccessibility(
  WidgetTester tester, {
  double textScale = 1,
  bool highContrast = false,
}) {
  useDefaultWindow(tester);
  final dispatcher = tester.platformDispatcher;
  dispatcher.textScaleFactorTestValue = textScale;
  dispatcher.accessibilityFeaturesTestValue = FakeAccessibilityFeatures(
    highContrast: highContrast,
  );
  addTearDown(dispatcher.clearTextScaleFactorTestValue);
  addTearDown(dispatcher.clearAccessibilityFeaturesTestValue);
}

final screenshotKey = GlobalKey();

/// [pumpApp] with the output folder picker wired and a boundary to capture.
Future<void> pumpA11yApp(
  WidgetTester tester,
  ScanController controller,
  AppLanguage language, {
  String picked = '/data/project-a',
  String pickedOutput = '/out-root',
  bool scannerUsable = true,
  void Function(Uri)? onOpen,
}) {
  // The debug banner would cover the language switch's focus ring.
  WidgetsApp.debugAllowBannerOverride = false;
  addTearDown(() => WidgetsApp.debugAllowBannerOverride = true);
  return tester.pumpWidget(
    RepaintBoundary(
      key: screenshotKey,
      child: CodecensusApp(
        controller: controller,
        language: unsavedLanguage(language),
        pickFolder: () async => picked,
        pickOutputFolder: () async => pickedOutput,
        openLocation: (uri) async {
          onOpen?.call(uri);
          return true;
        },
        scannerUsable: scannerUsable,
      ),
    ),
  );
}

/// One screen the app can show, and how to reach it.
class A11yScreen {
  const A11yScreen(this.name, this.open, {this.fits = true});

  final String name;
  final Future<void> Function(WidgetTester tester, AppLanguage language) open;

  /// Whether the stage fits the 800 x 600 window at 100% text with no
  /// scrolling. The long-path screens wrap two paths over many lines and
  /// may scroll; so does the dialog's own list.
  final bool fits;
}

/// Scrolls whatever scroll views hold [finder] until it is in the middle of
/// the view. The stage scrolls only at large text, and a dialog has its own.
Future<void> reveal(WidgetTester tester, Finder finder) async {
  // In the middle of the view, so the control round a label is whole too.
  await Scrollable.ensureVisible(tester.element(finder), alignment: 0.5);
  await tester.pumpAndSettle();
}

/// The scroll view of what is in front: the open dialog's, else the page's.
Finder frontScrollable() {
  final dialog = find.byType(Dialog);
  if (dialog.evaluate().isEmpty) return find.byType(Scrollable).first;
  return find
      .descendant(of: dialog.last, matching: find.byType(Scrollable))
      .first;
}

/// Back to the top of the screen, where the guidelines read the semantics
/// rectangles of the first screenful correctly.
Future<void> scrollToTop(WidgetTester tester) async {
  final scrollables = find.byType(Scrollable);
  for (final state in tester.stateList<ScrollableState>(scrollables)) {
    if (state.position.axis == Axis.vertical) state.position.jumpTo(0);
  }
  await tester.pump();
}

Future<void> _chooseFolder(WidgetTester tester, AppLanguage language) async {
  await tester.ensureVisible(find.text(textsOf(language).chooseFolder));
  await tester.pump();
  await tester.tap(find.text(textsOf(language).chooseFolder));
  await tester.pump();
}

/// [chooseAndStart], scrolling to the button first: at 200% the start
/// button can be below the first screenful.
Future<void> chooseAndStartScrolled(
  WidgetTester tester,
  AppLanguage language, {
  bool settle = true,
}) async {
  await _chooseFolder(tester, language);
  await tester.ensureVisible(find.text(textsOf(language).startScan));
  await tester.pump();
  await tester.tap(find.text(textsOf(language).startScan));
  if (settle) {
    await tester.pumpAndSettle();
  } else {
    await tester.pump();
  }
}

/// Taps the button with [key], scrolled into view first.
Future<void> tapKey(WidgetTester tester, String key) async {
  final finder = find.byKey(ValueKey(key));
  await tester.ensureVisible(finder);
  await tester.pump();
  await tester.tap(finder);
  await tester.pumpAndSettle();
}

/// A details report whose first coverage id and first dependency manifest are
/// [longJapanesePath], at the `plain` level, so the reviewer's tables hold a
/// value the grid cannot show whole.
List<int> longPathDetailsReport() {
  final raw = detailsReportRaw('maven-springboot-plain');
  final files = (raw['coverage']! as Map)['files']! as List;
  (files.first as Map)['id'] = longJapanesePath;
  final deps = (raw['dependencies']! as Map)['dependencies']! as List;
  (deps.first as Map)['manifest'] = longJapanesePath;
  return utf8.encode(jsonEncode(raw));
}

/// Opens the details dialog from the result.
Future<void> openDetailsDialog(WidgetTester tester) =>
    tapKey(tester, 'show-details');

/// Opens the details dialog and switches it to the details view.
Future<void> openDetails(WidgetTester tester, AppLanguage language) async {
  final l10n = textsOf(language);
  await openDetailsDialog(tester);
  // The dialog's own title may read the same as the toggle's segment, which
  // comes after it.
  final toggle = find
      .descendant(
        of: find.byKey(const ValueKey('details-dialog')),
        matching: find.text(l10n.viewDetails),
      )
      .last;
  await reveal(tester, toggle);
  await tester.tap(toggle);
  await tester.pump();
  await pumpUntil(tester, find.text(l10n.metaTitle));
  // The toggle's colors animate, and the clock only moves when pumped.
  await tester.pumpAndSettle();
}

/// A result screen: the controller reads [summary] and the run folder is
/// [runDir], or a folder holding [detailsReport] as its report. Returns after
/// the result is on screen.
Future<void> openResult(
  WidgetTester tester,
  AppLanguage language, {
  String summary = 'omissions',
  bool partial = true,
  io.Directory? runDir,
  List<int>? detailsReport,
  String picked = '/data/project-a',
}) async {
  final out = detailsReport == null ? runDir : outDirWith(detailsReport);
  await pumpA11yApp(
    tester,
    fakeController(
      runScan: (_, _) async => ScanSucceeded(
        out == null
            ? '/out/codecensus-report.json'
            : p.join(out.path, reportJsonFileName),
        partial: partial,
      ),
      readReport: (_) async => loadSummary(summary),
      runDir: out,
    ),
    language,
    picked: picked,
  );
  await chooseAndStartScrolled(tester, language);
}

/// Every screen, in the order the audit lists them.
final a11yScreens = <A11yScreen>[
  A11yScreen('idle', (tester, language) async {
    await pumpA11yApp(tester, fakeController(), language);
  }),
  A11yScreen('folder chosen, 200-character Japanese path', (
    tester,
    language,
  ) async {
    await pumpA11yApp(
      tester,
      fakeController(),
      language,
      picked: longJapanesePath,
      pickedOutput: longJapanesePath,
    );
    await _chooseFolder(tester, language);
    await tapKey(tester, 'change-output');
  }, fits: false),
  A11yScreen('names: plain', (tester, language) async {
    await pumpA11yApp(tester, fakeController(), language);
    await _chooseFolder(tester, language);
    await tapKey(tester, 'privacy-plain');
  }),
  A11yScreen('names info dialog', (tester, language) async {
    await pumpA11yApp(tester, fakeController(), language);
    await tapKey(tester, 'about-names');
  }, fits: false),
  A11yScreen('output info dialog', (tester, language) async {
    await pumpA11yApp(tester, fakeController(), language);
    await tapKey(tester, 'about-output');
  }, fits: false),
  A11yScreen('plain confirmation dialog', (tester, language) async {
    await pumpA11yApp(tester, fakeController(), language);
    await _chooseFolder(tester, language);
    await tapKey(tester, 'privacy-plain');
    await tester.ensureVisible(find.text(textsOf(language).startScan));
    await tester.pump();
    await tester.tap(find.text(textsOf(language).startScan));
    await tester.pumpAndSettle();
  }, fits: false),
  A11yScreen('scanning', (tester, language) async {
    final done = Completer<ScanOutcome>();
    addTearDown(() {
      if (!done.isCompleted) done.complete(const ScanCancelled());
    });
    late ScanControl control;
    await pumpA11yApp(
      tester,
      fakeController(
        runScan: (_, c) {
          control = c;
          return done.future;
        },
      ),
      language,
    );
    await chooseAndStartScrolled(tester, language, settle: false);
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 20));
    }
    control.reportProgress(const ProgressCounted(1234567, 9999999));
    await tester.pump();
  }),
  A11yScreen('cannot start', (tester, language) async {
    await pumpA11yApp(
      tester,
      fakeController(preflight: (_, _) async => PreflightProblem.inputMissing),
      language,
    );
    await chooseAndStartScrolled(tester, language);
  }),
  A11yScreen('failed, raw output open', (tester, language) async {
    await pumpA11yApp(
      tester,
      fakeController(
        runScan: (_, _) async => const ScanFailed(1, [
          'scanning 1 root(s)',
          'error: scan path does not exist: /x',
        ]),
      ),
      language,
    );
    await chooseAndStartScrolled(tester, language);
    await tapKey(tester, 'failure-details');
  }),
  A11yScreen('done, partial, 200-character folders', (tester, language) async {
    await openResult(
      tester,
      language,
      runDir: io.Directory(longJapanesePath),
      picked: longJapanesePath,
    );
  }, fits: false),
  A11yScreen('done, complete', (tester, language) async {
    await openResult(tester, language, summary: 'mixed-small', partial: false);
  }),
  A11yScreen('details dialog, partial', (tester, language) async {
    await openResult(tester, language);
    await openDetailsDialog(tester);
  }, fits: false),
  A11yScreen('details dialog, plain, long values', (tester, language) async {
    await openResult(
      tester,
      language,
      summary: 'mixed-small',
      partial: false,
      detailsReport: longPathDetailsReport(),
    );
    await openDetails(tester, language);
  }, fits: false),
  A11yScreen('missing scanner', (tester, language) async {
    await pumpA11yApp(tester, fakeController(), language, scannerUsable: false);
  }),
];

/// Fails when any visible paragraph is cut off by its box, in height or by an
/// ellipsis, unless [ellipsisOk] says the ellipsis has a tooltip.
void expectNoClippedText(WidgetTester tester, {String? at}) {
  for (final element in find.byType(RichText).evaluate()) {
    final render = element.renderObject;
    if (render is! RenderParagraph || !render.hasSize) continue;
    final text = render.text.toPlainText();
    if (text.trim().isEmpty) continue;
    final needed = render.getMaxIntrinsicHeight(render.size.width);
    expect(
      render.size.height + 0.5,
      greaterThanOrEqualTo(needed),
      reason:
          'text is clipped (${render.size.height} of $needed high)'
          '${at == null ? '' : ' $at'}: $text',
    );
    if (render.didExceedMaxLines) {
      var hasTooltip = false;
      element.visitAncestorElements((a) {
        if (a.widget is Tooltip) hasTooltip = true;
        return !hasTooltip;
      });
      expect(
        hasTooltip,
        isTrue,
        reason:
            'ellipsized text with no tooltip${at == null ? '' : ' $at'}: $text',
      );
    }
  }
}

/// [expectNoJapanese] for screens that show a Japanese folder path, which a
/// folder name may be in any language.
void expectNoJapaneseOutsidePaths(WidgetTester tester, AppLanguage language) {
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

/// [scrollThrough] with the clipped-text check at every step.
Future<Set<String>> scrollThroughChecked(
  WidgetTester tester,
  AppLanguage language,
) async {
  final seen = <String>{};
  if (find.byType(Scrollable).evaluate().isEmpty) {
    expect(tester.takeException(), isNull);
    expectNoClippedText(tester);
    return screenText(tester).toSet();
  }
  final scrollable = frontScrollable();
  for (var i = 0; i < 300; i++) {
    expect(tester.takeException(), isNull, reason: 'at step $i');
    expectNoClippedText(tester, at: 'at step $i');
    expectNoJapaneseOutsidePaths(tester, language);
    seen.addAll(screenText(tester));
    final position = tester.state<ScrollableState>(scrollable).position;
    if (position.pixels >= position.maxScrollExtent) break;
    position.jumpTo(position.pixels + 300);
    await tester.pump();
  }
  expect(tester.takeException(), isNull);
  return seen;
}

/// What the focused control is called: the text inside it, else the key of
/// the nearest widget that has one.
String? focusLabel() {
  final context = FocusManager.instance.primaryFocus?.context;
  if (context == null) return null;
  String? text;
  void visit(Element e) {
    if (text != null) return;
    final w = e.widget;
    if (w is Text) {
      text = w.data ?? w.textSpan?.toPlainText();
    } else {
      e.visitChildren(visit);
    }
  }

  (context as Element).visitChildren(visit);
  if (text != null) return text;
  String? key;
  context.visitAncestorElements((a) {
    final k = a.widget.key;
    if (k is ValueKey) key = '${k.value}';
    return key == null;
  });
  return key;
}

/// Presses Tab until the focus label is [label]; fails after [limit] presses
/// or when the focus comes back to where it started.
Future<void> tabTo(WidgetTester tester, String label, {int limit = 60}) async {
  final first = FocusManager.instance.primaryFocus;
  for (var i = 0; i < limit; i++) {
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pump();
    if (focusLabel() == label) return;
    if (FocusManager.instance.primaryFocus == first) break;
  }
  fail('Tab never reached "$label"');
}

/// Every label Tab reaches before the focus comes back to its first stop.
/// Two stops may read the same, so the first stop is told by its focus node.
Future<List<String>> tabStops(WidgetTester tester, {int limit = 80}) async {
  FocusManager.instance.primaryFocus?.unfocus();
  // Reading order goes by where the controls are now.
  await scrollToTop(tester);
  final stops = <String>[];
  FocusNode? first;
  for (var i = 0; i < limit; i++) {
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pump();
    final node = FocusManager.instance.primaryFocus;
    if (first != null && node == first) return stops;
    first ??= node;
    stops.add(focusLabel() ?? '<none>');
  }
  return stops;
}

/// The RGBA bytes of [rect] as the screen paints it now.
Future<Uint8List> pixelsOf(WidgetTester tester, Rect rect) async {
  final boundary =
      screenshotKey.currentContext!.findRenderObject()!
          as RenderRepaintBoundary;
  final image = await tester.runAsync(() => boundary.toImage());
  final bytes = await tester.runAsync(
    () => image!.toByteData(format: ui.ImageByteFormat.rawRgba),
  );
  final width = image!.width;
  final out = BytesBuilder();
  for (var y = rect.top.floor(); y < rect.bottom.ceil(); y++) {
    final start = (y * width + rect.left.floor()) * 4;
    out.add(bytes!.buffer.asUint8List(start, (rect.width.ceil()) * 4));
  }
  return out.toBytes();
}

/// Lets a fade finish. An animation starts counting at the first frame it is
/// built in, so one pump starts it and the next one runs it to the end.
/// A [Material] shape change starts its clock one frame later still.
Future<void> settle(WidgetTester tester) async {
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 400));
  await tester.pump(const Duration(milliseconds: 400));
}

/// The WCAG contrast ratio of two RGBA pixels at [i] in [a] and [b].
double _pixelContrast(Uint8List a, Uint8List b, int i) {
  double luminance(Uint8List px) {
    double channel(int v) {
      final c = v / 255;
      return c <= 0.04045
          ? c / 12.92
          : math.pow((c + 0.055) / 1.055, 2.4).toDouble();
    }

    return 0.2126 * channel(px[i]) +
        0.7152 * channel(px[i + 1]) +
        0.0722 * channel(px[i + 2]);
  }

  final la = luminance(a);
  final lb = luminance(b);
  return (math.max(la, lb) + 0.05) / (math.min(la, lb) + 0.05);
}

/// Null when the focused control shows a clearly visible focus indicator,
/// else why not. The bar is WCAG 2.2 "Focus Appearance" (2.4.13): the pixels
/// that change by at least 3:1 between the focused and the unfocused control
/// cover at least the area of a 2 px line round the control. A 10% tint or a
/// slightly lighter fill changes many pixels by far less than 3:1 and fails.
/// The control is compared with the keyboard highlight on (focused) and with
/// the focus taken off it.
Future<String?> focusProblem(WidgetTester tester) async {
  FocusManager.instance.highlightStrategy =
      FocusHighlightStrategy.alwaysTraditional;
  await settle(tester);
  final focused = FocusManager.instance.primaryFocus!;
  // A text field's focus is on its text; the field is the box drawn round it.
  var box = focused.context!.findRenderObject()! as RenderBox;
  focused.context!.visitAncestorElements((e) {
    if (e.widget is! InputDecorator) return true;
    box = e.findRenderObject()! as RenderBox;
    return false;
  });
  final control = box.localToGlobal(Offset.zero) & box.size;
  final rect = control
      .inflate(8)
      .intersect(Offset.zero & tester.view.physicalSize);
  final withFocus = await pixelsOf(tester, rect);

  focused.unfocus();
  await settle(tester);
  final withoutFocus = await pixelsOf(tester, rect);
  focused.requestFocus();
  await settle(tester);
  FocusManager.instance.highlightStrategy = FocusHighlightStrategy.automatic;

  var strong = 0;
  for (var i = 0; i < withFocus.length; i += 4) {
    if (_pixelContrast(withFocus, withoutFocus, i) >= 3) strong++;
  }
  final needed = 2 * (2 * control.width + 2 * control.height);
  if (strong >= needed) return null;
  return '$strong pixels change by 3:1 or more, $needed needed '
      '(a 2 px line round ${control.size})';
}
