import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/l10n/app_localizations.dart';
import 'package:codecensus_desktop/scan/details_worker.dart';
import 'package:codecensus_desktop/ui/details_view.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

import 'details_support.dart';

/// Every string the screen draws: text, text fields and their hints.
List<String> screenText(WidgetTester tester) => [
  for (final w in tester.widgetList<RichText>(find.byType(RichText)))
    w.text.toPlainText(),
  for (final w in tester.widgetList<EditableText>(find.byType(EditableText)))
    w.controller.text,
  for (final w in tester.widgetList<TextField>(find.byType(TextField)))
    ?w.decoration?.hintText,
];

Future<List<Uri>> pumpDetails(
  WidgetTester tester,
  Directory outDir, {
  DetailsStarter start = DetailsWorker.start,
  Finder? until,
}) async {
  tester.view.physicalSize = const Size(1100, 6000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final opened = <Uri>[];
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
          children: [
            DetailsView(
              outDir: outDir,
              openLocation: (uri) async {
                opened.add(uri);
                return true;
              },
              start: start,
            ),
          ],
        ),
      ),
    ),
  );
  expect(find.byKey(const ValueKey('details-loading')), findsOneWidget);
  await pumpUntil(tester, until ?? find.text('スキャンの情報'));
  return opened;
}

Future<Directory> pumpReport(WidgetTester tester, String name) async {
  final dir = outDirWith(detailsReportBytes(name));
  await pumpDetails(tester, dir);
  return dir;
}

Future<void> search(WidgetTester tester, String table, String query) async {
  await tester.enterText(find.byKey(ValueKey('search:$table')), query);
  await tester.pump();
  // The worker answers from another isolate.
  await tester.runAsync(
    () => Future<void>.delayed(const Duration(milliseconds: 100)),
  );
  await tester.pump();
}

/// A table cell or label showing exactly [text], not the search field.
Finder cell(String text) =>
    find.byWidgetPredicate((w) => w is Text && w.data == text);

String countText(WidgetTester tester, String table) =>
    tester.widget<Text>(find.byKey(ValueKey('table-count:$table'))).data!;

void main() {
  testWidgets('shows scanner and schema version, scan time and settings', (
    tester,
  ) async {
    final json = detailsReportRaw('maven-springboot-hashed');
    final meta = json['meta'] as Map<String, Object?>;
    final options = meta['options'] as Map<String, Object?>;
    await pumpReport(tester, 'maven-springboot-hashed');

    expect(
      find.text('スキャナーのバージョン: ${meta['collector_version']}'),
      findsOneWidget,
    );
    expect(
      find.text('レポート形式のバージョン: ${meta['schema_version']}'),
      findsOneWidget,
    );
    expect(find.text('スキャン日時（UTC）: ${meta['generated_at']}'), findsOneWidget);
    expect(find.text('スキャンを実行したOS: ${meta['host_os_family']}'), findsOneWidget);
    expect(find.text('所要時間: ${meta['duration_ms']}ミリ秒'), findsOneWidget);
    expect(
      find.text('スキャン対象のフォルダー数: ${options['root_count']}'),
      findsOneWidget,
    );
    expect(find.textContaining('ファイルサイズの上限'), findsOneWidget);
  });

  group('privacy level stays visible', () {
    for (final privacy in detailsPrivacies) {
      testWidgets(privacy, (tester) async {
        await pumpReport(tester, 'maven-springboot-$privacy');
        expect(find.textContaining('プライバシー設定: $privacy'), findsWidgets);
        for (final table in [
          'coverage',
          'dependencies',
          'runtimes',
          'touchpoints',
        ]) {
          expect(
            find.byKey(ValueKey('table-privacy:$table')),
            findsOneWidget,
            reason: '$privacy $table',
          );
          expect(
            tester
                .widget<Text>(find.byKey(ValueKey('table-privacy:$table')))
                .data,
            'プライバシー設定: $privacy',
          );
        }
      });
    }
  });

  testWidgets('table counts and first rows match the report', (tester) async {
    final json = detailsReportRaw('maven-springboot-plain');
    await pumpReport(tester, 'maven-springboot-plain');
    final files = (json['coverage'] as Map)['files'] as List;
    final deps = (json['dependencies'] as Map)['dependencies'] as List;
    final targets = (json['runtimes'] as Map)['targets'] as List;

    expect(countText(tester, 'coverage'), '${files.length}件');
    expect(countText(tester, 'dependencies'), '${deps.length}件');
    expect(countText(tester, 'runtimes'), '${targets.length}件');

    final first = files.first as Map<String, Object?>;
    expect(find.text(first['id'] as String), findsWidgets);
    final dep = deps.first as Map<String, Object?>;
    final c = dep['coordinate'] as Map<String, Object?>;
    expect(find.text('${c['namespace']}:${c['name']}'), findsWidgets);
    expect(find.text('java_version_property'), findsOneWidget);
    expect(find.text('17'), findsWidgets);
  });

  testWidgets('dependency visibility counts match the report summary', (
    tester,
  ) async {
    final json = detailsReportRaw('maven-springboot-hashed');
    final by =
        ((json['dependencies'] as Map)['summary'] as Map)['by_visibility']
            as Map<String, Object?>;
    await pumpReport(tester, 'maven-springboot-hashed');
    expect(find.text('公開ライブラリ: ${by['public']}件'), findsOneWidget);
    expect(
      find.text('スキャン内で宣言されたもの: ${by['declared_in_scan']}件'),
      findsOneWidget,
    );
    expect(find.text('公開されていないもの: ${by['not_public']}件'), findsOneWidget);
  });

  testWidgets('touchpoints list the databases, queues and web services found', (
    tester,
  ) async {
    await pumpReport(tester, 'touchpoints-java-hashed');
    final json = detailsReportRaw('touchpoints-java-hashed');
    final tp = json['touchpoints'] as Map<String, Object?>;
    final mysql = (tp['databases'] as Map)['mysql'] as Map<String, Object?>;
    expect(find.text('databases'), findsWidgets);
    expect(find.text('mysql'), findsOneWidget);
    expect('${mysql['files']}/${mysql['evidence']}', '2/3');
    for (final name in ['activemq', 'soap_api']) {
      await search(tester, 'touchpoints', name);
      expect(cell(name), findsOneWidget, reason: name);
    }
  });

  group('search', () {
    testWidgets('filters each table and counts the matches', (tester) async {
      final json = detailsReportRaw('maven-springboot-plain');
      await pumpReport(tester, 'maven-springboot-plain');
      final files = (json['coverage'] as Map)['files'] as List;
      final deps = (json['dependencies'] as Map)['dependencies'] as List;

      final inService = files
          .where((f) => (f as Map)['id'].toString().contains('orders-service'))
          .length;
      await search(tester, 'coverage', 'ORDERS-SERVICE');
      expect(countText(tester, 'coverage'), '$inService / ${files.length}件');
      expect(inService, greaterThan(0));

      final jackson = deps
          .where(
            (d) => '${((d as Map)['coordinate'] as Map)['name']}'.contains(
              'jackson',
            ),
          )
          .length;
      await search(tester, 'dependencies', 'jackson');
      expect(countText(tester, 'dependencies'), '$jackson / ${deps.length}件');
      expect(find.textContaining('jackson'), findsWidgets);
      expect(find.text('lombok'), findsNothing);

      await search(tester, 'runtimes', 'release');
      expect(countText(tester, 'runtimes'), '1 / 2件');
      expect(find.text('java_version_property'), findsNothing);
    });

    testWidgets('a search without a match says so; clearing it restores all', (
      tester,
    ) async {
      await pumpReport(tester, 'maven-springboot-plain');
      final total = countText(tester, 'dependencies');
      await search(tester, 'dependencies', 'no-such-library-zzz');
      expect(find.text('検索に一致する行はありません。'), findsOneWidget);
      expect(countText(tester, 'dependencies'), startsWith('0 / '));

      await search(tester, 'dependencies', '');
      expect(find.text('検索に一致する行はありません。'), findsNothing);
      expect(countText(tester, 'dependencies'), total);
    });

    testWidgets('matches the version, scope and manifest a row shows', (
      tester,
    ) async {
      final json = detailsReportRaw('maven-springboot-plain');
      await pumpReport(tester, 'maven-springboot-plain');
      final deps = (json['dependencies'] as Map)['dependencies'] as List;
      final version = deps
          .map((d) => ((d as Map)['version'] as Map)['value'])
          .whereType<String>()
          .first;
      final withVersion = deps
          .where((d) => ((d as Map)['version'] as Map)['value'] == version)
          .length;
      await search(tester, 'dependencies', version);
      expect(
        countText(tester, 'dependencies'),
        '$withVersion / ${deps.length}件',
      );
    });

    // The hint says the search covers the items shown, so a value the table
    // does not show, here the visibility and the build system's package
    // system, finds nothing.
    testWidgets('does not match a value the table does not show', (
      tester,
    ) async {
      await pumpReport(tester, 'maven-springboot-plain');
      final total = countText(tester, 'dependencies');
      for (final hidden in ['declared_in_scan', 'not_public']) {
        await search(tester, 'dependencies', hidden);
        expect(
          countText(tester, 'dependencies'),
          startsWith('0 / '),
          reason: hidden,
        );
        expect(find.text('検索に一致する行はありません。'), findsOneWidget);
      }
      await search(tester, 'dependencies', '');
      expect(countText(tester, 'dependencies'), total);
    });

    testWidgets('touchpoints search matches the category and the name', (
      tester,
    ) async {
      await pumpReport(tester, 'touchpoints-java-hashed');
      final total = int.parse(
        countText(tester, 'touchpoints').replaceAll('件', ''),
      );
      await search(tester, 'touchpoints', 'queues');
      final queues = int.parse(
        countText(tester, 'touchpoints').split(' / ').first,
      );
      expect(queues, inInclusiveRange(1, total - 1));
      await search(tester, 'touchpoints', 'mysql');
      expect(countText(tester, 'touchpoints'), '1 / $total件');
    });
  });

  group('aggregate', () {
    testWidgets('explains the empty per-file table instead of an empty grid', (
      tester,
    ) async {
      final json = detailsReportRaw('maven-springboot-aggregate');
      final total = (json['coverage'] as Map)['files_total'];
      await pumpReport(tester, 'maven-springboot-aggregate');
      expect(find.byKey(const ValueKey('search:coverage')), findsNothing);
      expect(find.byKey(const ValueKey('table-count:coverage')), findsNothing);
      final empty = tester.widget<Text>(
        find.byKey(const ValueKey('table-empty:coverage')),
      );
      expect(empty.data, contains('aggregate'));
      expect(empty.data, contains('ファイルごとの記録はレポートに含まれません'));
      expect(empty.data, contains('$total件'));
    });

    testWidgets('explains which dependency fields are not in the report', (
      tester,
    ) async {
      await pumpReport(tester, 'maven-springboot-aggregate');
      expect(find.textContaining('宣言元と、公開ライブラリ以外の名前や識別子'), findsOneWidget);
      expect(find.textContaining('宣言元はレポートに含まれません'), findsOneWidget);
      // The counts of what is not listed are still shown.
      expect(find.text('スキャン内で宣言されたもの: 5件'), findsOneWidget);
      expect(find.text('公開されていないもの: 3件'), findsOneWidget);
    });

    testWidgets('a report with no runtimes says so without blaming privacy', (
      tester,
    ) async {
      await pumpReport(tester, 'touchpoints-java-aggregate');
      expect(
        find.byKey(const ValueKey('table-empty:runtimes')),
        findsOneWidget,
      );
      expect(find.text('ビルドファイルに宣言されたランタイムはありません。'), findsOneWidget);
    });
  });

  group('hashed and plain', () {
    testWidgets('hashed shows hashes and tells which libraries are named', (
      tester,
    ) async {
      final json = detailsReportRaw('maven-springboot-hashed');
      await pumpReport(tester, 'maven-springboot-hashed');
      final files = (json['coverage'] as Map)['files'] as List;
      expect(find.text((files.first as Map)['id'] as String), findsWidgets);
      expect(find.textContaining('識別子（ハッシュ）'), findsOneWidget);
      expect(find.byKey(const ValueKey('table-empty:coverage')), findsNothing);
    });

    testWidgets('plain shows no aggregate explanation', (tester) async {
      await pumpReport(tester, 'maven-springboot-plain');
      expect(find.textContaining('aggregate のため'), findsNothing);
    });
  });

  group('secrets', () {
    testWidgets('show counts per kind and in total', (tester) async {
      final json = detailsReportRaw('secrets-planted-hashed');
      final secrets = json['secrets'] as Map<String, Object?>;
      await pumpReport(tester, 'secrets-planted-hashed');
      expect(find.text('検出の合計: ${secrets['total']}件'), findsOneWidget);
      expect(
        find.text('調べたファイル: ${secrets['files_scanned']}件'),
        findsOneWidget,
      );
      for (final MapEntry(:key, :value) in (secrets['kinds'] as Map).entries) {
        final c = value as Map<String, Object?>;
        expect(find.text(key as String), findsOneWidget);
        expect(find.text('${c['occurrences']}'), findsWidgets);
      }
    });

    /// Every run of 12 or more value characters in `fixtures/secrets-planted`:
    /// the planted secrets, the decoys, and some ordinary words. None of them
    /// may appear on screen. The values are read from the fixture, so the
    /// test holds no secret of its own.
    final plantedValues = <String>{
      for (final f in Directory(
        '../fixtures/secrets-planted',
      ).listSync(recursive: true).whereType<File>())
        for (final m in RegExp(
          r'[A-Za-z0-9_.!&$+/-]{12,}',
        ).allMatches(f.readAsStringSync()))
          m.group(0)!,
    };

    test('the fixture yields candidate values, including long keys', () {
      expect(plantedValues.length, greaterThan(10));
      expect(plantedValues.any((v) => v.length >= 32), isTrue);
    });

    for (final privacy in detailsPrivacies) {
      testWidgets('no planted value appears in any text at $privacy', (
        tester,
      ) async {
        final values = plantedValues;
        final report = utf8.decode(
          detailsReportBytes('secrets-planted-$privacy'),
        );
        for (final v in values) {
          expect(report, isNot(contains(v)), reason: 'the report holds $v');
        }
        await pumpReport(tester, 'secrets-planted-$privacy');
        final text = screenText(tester).join('\n');
        for (final v in values) {
          expect(text, isNot(contains(v)), reason: v);
        }
      });
    }

    testWidgets(
      'a value, snippet or location in the secrets section is not shown',
      (tester) async {
        final json = detailsReportRaw('secrets-planted-plain');
        final secrets = json['secrets'] as Map<String, Object?>;
        final first =
            (secrets['kinds'] as Map).values.first as Map<String, Object?>;
        first['value'] = 'LEAKED-VALUE-1';
        first['sample'] = 'LEAKED-SAMPLE-2';
        first['location'] = 'LEAKED-PLACE-3';
        secrets['snippets'] = ['LEAKED-SNIPPET-4'];
        secrets['values'] = {'LEAKED-KEY-5': 'LEAKED-VALUE-6'};
        final dir = outDirWith(utf8.encode(jsonEncode(json)));
        await pumpDetails(tester, dir);
        expect(find.text('検出の合計: ${secrets['total']}件'), findsOneWidget);
        expect(screenText(tester).join('\n'), isNot(contains('LEAKED')));
      },
    );
  });

  testWidgets('shows no score, percentage or verdict, and states the limits', (
    tester,
  ) async {
    for (final name in detailsReportNames) {
      await pumpReport(tester, name);
      final text = screenText(tester).join('\n');
      expect(text, isNot(contains('%')), reason: name);
      expect(text, isNot(contains('％')), reason: name);
      expect(
        text,
        isNot(matches(RegExp(r'スコア|ランク|\d\s*点|判定結果|合格|不合格'))),
        reason: name,
      );
      expect(text, contains('静的解析の限界'), reason: name);
      expect(text, contains('脆弱性、コンプライアンス、安全性、コスト、リスクを評価したものではありません'));
      await tester.pumpWidget(const SizedBox.shrink());
    }
  });

  testWidgets('opens the HTML report beside the JSON', (tester) async {
    final dir = outDirWith(detailsReportBytes('touchpoints-java-hashed'));
    final opened = await pumpDetails(tester, dir);
    final button = find.byKey(const ValueKey('details-open-report'));
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pump();
    expect(opened, [Uri.file(p.join(dir.path, 'codecensus-report.html'))]);
  });

  testWidgets('reviewing leaves the report files byte for byte unchanged', (
    tester,
  ) async {
    final dir = outDirWith(detailsReportBytes('maven-springboot-plain'));
    final json = File(p.join(dir.path, 'codecensus-report.json'));
    final html = File(p.join(dir.path, 'codecensus-report.html'));
    final before = (json.readAsBytesSync(), html.readAsBytesSync());
    final listing = dir.listSync().map((e) => e.path).toList()..sort();
    await pumpDetails(tester, dir);
    await search(tester, 'dependencies', 'jackson');
    await search(tester, 'coverage', 'pom');
    await tester.drag(
      find.byKey(const ValueKey('table:coverage')).first,
      const Offset(0, -50),
    );
    await tester.pump();
    expect(json.readAsBytesSync(), before.$1);
    expect(html.readAsBytesSync(), before.$2);
    expect(dir.listSync().map((e) => e.path).toList()..sort(), listing);
  });

  testWidgets('a report that cannot be read shows a message', (tester) async {
    final dir = outDirWith(utf8.encode('{"meta": 1}'));
    await pumpDetails(
      tester,
      dir,
      until: find.byKey(const ValueKey('details-failed')),
    );
    expect(find.textContaining('レポートを読み込めませんでした'), findsOneWidget);
  });

  testWidgets('only the rows in view are built, however many there are', (
    tester,
  ) async {
    final json = detailsReportRaw('maven-springboot-hashed');
    final coverage = json['coverage'] as Map<String, Object?>;
    final template = (coverage['files'] as List).first as Map<String, Object?>;
    coverage['files'] = [
      for (var i = 0; i < 50000; i++)
        {...template, 'id': 'file-${i.toString().padLeft(6, '0')}'},
    ];
    final dir = outDirWith(utf8.encode(jsonEncode(json)));
    await tester.runAsync(() async {});
    await pumpDetails(tester, dir);

    expect(countText(tester, 'coverage'), '50,000件');
    expect(find.text('file-000000'), findsOneWidget);
    expect(find.text('file-049999'), findsNothing);
    final built = find.descendant(
      of: find.byKey(const ValueKey('table:coverage')),
      matching: find.textContaining('file-'),
    );
    expect(built.evaluate().length, lessThan(40));

    await search(tester, 'coverage', 'file-04999');
    expect(countText(tester, 'coverage'), '10 / 50,000件');
    expect(find.text('file-049990'), findsOneWidget);
  });
}
