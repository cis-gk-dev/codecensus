@Skip('Not yet updated for the one-screen GUI; the owner skipped accessibility and keyboard checks for now.')
library;

// A customer's shared drive gives folder paths of 200 characters or more, all
// of it Japanese (#71). The folder section, the output folder and the result
// show such a path whole: wrapped onto lines, never ellipsized, never wider
// than the window, at the normal text size and at 200%.
import 'package:codecensus_desktop/app_language.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';

import 'a11y_support.dart';
import 'localized_support.dart';

/// The paragraphs on screen that hold the whole long path.
List<RenderParagraph> pathParagraphs() => [
  for (final element in find.byType(RichText).evaluate())
    if (element.renderObject case final RenderParagraph render
        when render.text.toPlainText().contains(longJapanesePath))
      render,
];

void expectPathShownWhole(WidgetTester tester, {required int atLeast}) {
  final paragraphs = pathParagraphs();
  expect(
    paragraphs.length,
    greaterThanOrEqualTo(atLeast),
    reason: 'the path is not on screen whole',
  );
  final width = tester.view.physicalSize.width;
  for (final paragraph in paragraphs) {
    expect(paragraph.didExceedMaxLines, isFalse, reason: 'path is cut off');
    final box = paragraph.localToGlobal(Offset.zero) & paragraph.size;
    expect(box.left, greaterThanOrEqualTo(0));
    expect(box.right, lessThanOrEqualTo(width));
    // A path longer than a line has to wrap rather than run on.
    expect(paragraph.size.height, greaterThan(paragraph.preferredLineHeight));
  }
}

void main() {
  for (final language in AppLanguage.values) {
    for (final scale in [1.0, 2.0]) {
      group('${language.name} at ${scale * 100}%', () {
        testWidgets('the selected folder and the output folder', (
          tester,
        ) async {
          useAccessibility(tester, textScale: scale);
          await a11yScreens
              .firstWhere((s) => s.name.startsWith('folder chosen'))
              .open(tester, language);
          // The list builds what is near the screen, so each folder is
          // looked at where it is.
          await reveal(tester, find.text(textsOf(language).folderHeading));
          expectPathShownWhole(tester, atLeast: 1);
          await reveal(tester, find.text(textsOf(language).changeOutput));
          expectPathShownWhole(tester, atLeast: 1);
          expect(tester.takeException(), isNull);
        });

        testWidgets('the result screen still shows both folders', (
          tester,
        ) async {
          useAccessibility(tester, textScale: scale);
          await a11yScreens
              .firstWhere((s) => s.name.startsWith('result, partial'))
              .open(tester, language);
          await reveal(tester, find.text(textsOf(language).folderHeading));
          expectPathShownWhole(tester, atLeast: 1);
          await reveal(tester, find.text(textsOf(language).changeOutput));
          expectPathShownWhole(tester, atLeast: 1);
          expect(tester.takeException(), isNull);
        });
      });
    }
  }
}
