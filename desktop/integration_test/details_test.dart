// Measures the details view on a large report in the real app: how long until
// it shows content, whether the UI isolate stalls while the report loads, and
// how long its frames take while a table scrolls and a search runs.
//
//   cargo build --release
//   (cd .. && target/release/codecensus scan "$(desktop/tool/make_large_fixture.sh 330)" --out "$OUT")
//   flutter test integration_test/details_test.dart -d macos \
//     --dart-define=DETAILS_DIR="$OUT"
//
// 330 copies of fixtures/ give a report with about 103,000 coverage rows.
// Run with `--profile` for numbers a release build would show; the numbers
// are printed, and the test fails only when the view never loads.
import 'dart:async';
import 'dart:io';
import 'dart:ui';

import 'package:codecensus_desktop/l10n/app_localizations.dart';
import 'package:codecensus_desktop/ui/details_view.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';

const detailsDir = String.fromEnvironment('DETAILS_DIR');

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  binding.framePolicy = LiveTestWidgetsFlutterBindingFramePolicy.fullyLive;

  testWidgets('details view on a large report', (tester) async {
    expect(detailsDir, isNotEmpty, reason: 'pass --dart-define=DETAILS_DIR');
    final json = File('$detailsDir/codecensus-report.json');
    final megabytes = (json.lengthSync() / 1e6).toStringAsFixed(1);

    final frames = <FrameTiming>[];
    void onTimings(List<FrameTiming> t) => frames.addAll(t);
    binding.platformDispatcher.onReportTimings = onTimings;

    // How long this isolate goes without running a 4 ms timer.
    final clock = Stopwatch()..start();
    var last = clock.elapsedMicroseconds;
    var worstStallUs = 0;
    final probe = Timer.periodic(const Duration(milliseconds: 4), (_) {
      final now = clock.elapsedMicroseconds;
      if (now - last > worstStallUs) worstStallUs = now - last;
      last = now;
    });

    final loaded = Stopwatch()..start();
    await tester.pumpWidget(
      MaterialApp(
        localizationsDelegates: const [
          AppLocalizations.delegate,
          GlobalMaterialLocalizations.delegate,
          GlobalWidgetsLocalizations.delegate,
          GlobalCupertinoLocalizations.delegate,
        ],
        locale: const Locale('ja'),
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(
          body: ListView(
            padding: const EdgeInsets.all(24),
            children: [
              DetailsView(
                outDir: Directory(detailsDir),
                openLocation: (_) async => true,
              ),
            ],
          ),
        ),
      ),
    );
    final firstFrameMs = loaded.elapsedMilliseconds;
    expect(find.text('レポートを読み込んでいます'), findsOneWidget);
    while (find.text('スキャンの情報').evaluate().isEmpty) {
      expect(loaded.elapsed.inSeconds, lessThan(60), reason: 'never loaded');
      await tester.pump(const Duration(milliseconds: 5));
    }
    final contentMs = loaded.elapsedMilliseconds;
    await tester.pump(const Duration(milliseconds: 100));
    final loadStallMs = worstStallUs / 1000;
    final loadFrames = frames.length;

    final count = tester
        .widget<Text>(find.byKey(const ValueKey('table-count:coverage')))
        .data;

    // Scroll the coverage table through its rows.
    final table = find.descendant(
      of: find.byKey(const ValueKey('table:coverage')),
      matching: find.byType(Scrollable),
    );
    final vertical = table.last;
    await tester.ensureVisible(find.byKey(const ValueKey('search:coverage')));
    await tester.pump();
    final scrollFrom = frames.length;
    final scroll = Stopwatch()..start();
    for (var i = 0; i < 12; i++) {
      await tester.fling(vertical, const Offset(0, -3000), 6000);
      await tester.pump(const Duration(milliseconds: 400));
    }
    final scrollMs = scroll.elapsedMilliseconds;
    final scrollFrames = frames.sublist(scrollFrom);

    // Type a search the way a person does, one key at a time.
    final searchFrom = frames.length;
    final field = find.byKey(const ValueKey('search:coverage'));
    final search = Stopwatch()..start();
    var typed = '';
    for (final ch in 'a1b2'.split('')) {
      typed += ch;
      // The platform text input is not wired to the test, so call the
      // handler the field calls for each key.
      tester.widget<TextField>(field).onChanged!(typed);
      await tester.pump(const Duration(milliseconds: 120));
    }
    String shown() => tester
        .widget<Text>(find.byKey(const ValueKey('table-count:coverage')))
        .data!;
    while (!shown().contains('/') && search.elapsed.inSeconds < 10) {
      await tester.pump(const Duration(milliseconds: 10));
    }
    final searchMs = search.elapsedMilliseconds;
    final searchFrames = frames.sublist(searchFrom);
    final searchResult = shown();
    probe.cancel();
    binding.platformDispatcher.onReportTimings = null;

    String stats(List<FrameTiming> f) {
      if (f.isEmpty) return 'no frames';
      double ms(Duration d) => d.inMicroseconds / 1000;
      final build = f.map((t) => ms(t.buildDuration)).toList()..sort();
      final raster = f.map((t) => ms(t.rasterDuration)).toList()..sort();
      final total = f.map((t) => ms(t.totalSpan)).toList()..sort();
      final slow = f.where((t) => ms(t.totalSpan) > 16.7).length;
      return '${f.length} frames, build p50/max ${build[build.length ~/ 2].toStringAsFixed(1)}/${build.last.toStringAsFixed(1)} ms,'
          ' raster p50/max ${raster[raster.length ~/ 2].toStringAsFixed(1)}/${raster.last.toStringAsFixed(1)} ms,'
          ' total span max ${total.last.toStringAsFixed(1)} ms, over 16.7 ms: $slow';
    }

    // ignore: avoid_print
    print('''
DETAILS-PERF report=$megabytes MB coverage-table=$count
DETAILS-PERF first frame (loading indicator): $firstFrameMs ms
DETAILS-PERF content visible: $contentMs ms after the view was built
DETAILS-PERF worst UI-isolate stall while loading: ${loadStallMs.toStringAsFixed(1)} ms
DETAILS-PERF load: ${stats(frames.sublist(0, loadFrames))}
DETAILS-PERF scroll (12 flings, $scrollMs ms): ${stats(scrollFrames)}
DETAILS-PERF search "a1b2" typed: $searchResult after $searchMs ms: ${stats(searchFrames)}
''');
  });
}
