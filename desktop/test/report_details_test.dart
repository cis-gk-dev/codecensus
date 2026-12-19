import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:codecensus_desktop/scan/details_worker.dart';
import 'package:codecensus_desktop/scan/json_sections.dart';
import 'package:codecensus_desktop/scan/report_details.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:flutter_test/flutter_test.dart';

import 'details_support.dart';

Map<String, Object?> raw(String name) => detailsReportRaw(name);

void main() {
  group('rows and counts match the report JSON', () {
    for (final name in detailsReportNames) {
      test(name, () {
        final json = raw(name);
        final d = ReportDetails.parse(detailsReportBytes(name));
        final meta = json['meta'] as Map<String, Object?>;
        final options = meta['options'] as Map<String, Object?>;
        expect(d.meta.collectorVersion, meta['collector_version']);
        expect(d.meta.schemaVersion, meta['schema_version']);
        expect(d.meta.generatedAt, meta['generated_at']);
        expect(d.meta.hostOsFamily, meta['host_os_family']);
        expect(d.meta.durationMs, meta['duration_ms']);
        expect(d.meta.privacy.cliValue, meta['privacy']);
        expect(d.meta.rootCount, options['root_count']);
        expect(d.meta.maxFileSizeBytes, options['max_file_size_bytes']);

        final coverage = json['coverage'] as Map<String, Object?>;
        final files = coverage['files'] as List;
        expect(d.coverage.filesTotal, coverage['files_total']);
        expect(d.coverage.rows, hasLength(files.length));
        for (var i = 0; i < files.length; i++) {
          final f = files[i] as Map<String, Object?>;
          final row = d.coverage.rows[i];
          expect(row.id, f['id']);
          expect(row.status, f['status']);
          expect(row.reason, f['reason'] ?? f['error']);
        }

        final deps = json['dependencies'] as Map<String, Object?>;
        final depRows = deps['dependencies'] as List;
        expect(d.dependencies.rows, hasLength(depRows.length));
        for (var i = 0; i < depRows.length; i++) {
          final r = depRows[i] as Map<String, Object?>;
          final c = r['coordinate'] as Map<String, Object?>;
          final row = d.dependencies.rows[i];
          expect(
            row.name,
            c['name'] == null
                ? null
                : [
                    if (c['namespace'] != null) c['namespace'],
                    c['name'],
                  ].join(':'),
          );
          expect(row.id, c['id']);
          expect(row.role, r['role']);
          expect(row.scope, r['scope']);
          expect(row.buildSystem, r['build_system']);
          expect(row.manifest, r['manifest']);
          expect(row.version.status, (r['version'] as Map)['status']);
          expect(row.version.value, (r['version'] as Map)['value']);
        }
        final visibility = ((deps['summary'] as Map)['by_visibility'] as Map)
            .cast<String, int>();
        expect(d.dependencies.byVisibility, visibility);

        final targets = (json['runtimes'] as Map)['targets'] as List;
        expect(d.runtimes, hasLength(targets.length));
        for (var i = 0; i < targets.length; i++) {
          final t = targets[i] as Map<String, Object?>;
          expect(d.runtimes[i].platform, t['platform']);
          expect(d.runtimes[i].kind, t['kind']);
          expect(d.runtimes[i].version, t['version']);
          expect(d.runtimes[i].manifest, t['manifest']);
        }

        final secrets = json['secrets'] as Map<String, Object?>;
        expect(d.secrets.filesScanned, secrets['files_scanned']);
        expect(d.secrets.filesWithSecrets, secrets['files_with_secrets']);
        expect(d.secrets.total, secrets['total']);
        final kinds = secrets['kinds'] as Map<String, Object?>;
        expect(d.secrets.kinds.map((k) => k.kind), kinds.keys);
        for (final k in d.secrets.kinds) {
          final c = kinds[k.kind] as Map<String, Object?>;
          expect((k.files, k.occurrences), (c['files'], c['occurrences']));
        }
      });
    }
  });

  group('touchpoints', () {
    test('lists every non-empty tally and config key, nothing else', () {
      for (final name in detailsReportNames) {
        final tp = raw(name)['touchpoints'] as Map<String, Object?>;
        final expected = <String>[];
        for (final MapEntry(key: category, value: section) in tp.entries) {
          final map = section as Map<String, Object?>;
          if (category == 'file_io') {
            if (map['files'] != 0 || map['evidence'] != 0) {
              expected.add(
                'file_io/file_io/${map['files']}/${map['evidence']}',
              );
            }
          } else if (category == 'config_keys') {
            for (final MapEntry(:key, :value) in map.entries) {
              if (value != 0) expected.add('$category/$key/null/$value');
            }
          } else {
            for (final MapEntry(:key, :value) in map.entries) {
              final t = value as Map<String, Object?>;
              if (t['files'] != 0 || t['evidence'] != 0) {
                expected.add('$category/$key/${t['files']}/${t['evidence']}');
              }
            }
          }
        }
        final d = ReportDetails.parse(detailsReportBytes(name));
        expect(
          [
            for (final r in d.touchpoints)
              '${r.category}/${r.name}/${r.files}/${r.count}',
          ],
          expected,
          reason: name,
        );
      }
    });

    test('touchpoints-java reports databases, queues and web services', () {
      final d = ReportDetails.parse(
        detailsReportBytes('touchpoints-java-hashed'),
      );
      final names = {for (final r in d.touchpoints) '${r.category}/${r.name}'};
      expect(
        names,
        containsAll([
          'databases/mysql',
          'queues/activemq',
          'web_services/soap_api',
        ]),
      );
      final mysql = d.touchpoints.firstWhere((r) => r.name == 'mysql');
      expect((mysql.files, mysql.count), (2, 3));
    });
  });

  group('identifiers at each privacy level', () {
    final hex16 = RegExp(r'^[0-9a-f]{16}$');

    test('hashed: files are hashes, non-public coordinates are ids', () {
      final d = ReportDetails.parse(
        detailsReportBytes('maven-springboot-hashed'),
      );
      expect(d.meta.privacy, Privacy.hashed);
      expect(d.coverage.rows, isNotEmpty);
      expect(d.coverage.rows.every((r) => hex16.hasMatch(r.id)), isTrue);
      final hidden = d.dependencies.rows.where((r) => r.visibility != 'public');
      expect(hidden, isNotEmpty);
      for (final r in hidden) {
        expect(r.name, isNull);
        expect(r.id, matches(hex16));
      }
      final public = d.dependencies.rows.where((r) => r.visibility == 'public');
      expect(public.every((r) => r.name != null && r.id == null), isTrue);
      expect(d.dependencies.rows.every((r) => r.manifest != null), isTrue);
    });

    test('plain: files are paths and every coordinate has a name', () {
      final d = ReportDetails.parse(
        detailsReportBytes('maven-springboot-plain'),
      );
      expect(d.meta.privacy, Privacy.plain);
      expect(d.coverage.rows.map((r) => r.id), contains('pom.xml'));
      expect(d.dependencies.rows.every((r) => r.name != null), isTrue);
      expect(
        d.dependencies.rows.map((r) => r.manifest),
        everyElement(endsWith('pom.xml')),
      );
      expect(
        d.runtimes.every((r) => r.manifest?.endsWith('pom.xml') ?? false),
        isTrue,
      );
    });

    test('aggregate: no per-entity identifier, only public names', () {
      final d = ReportDetails.parse(
        detailsReportBytes('maven-springboot-aggregate'),
      );
      expect(d.meta.privacy, Privacy.aggregate);
      expect(d.coverage.rows, isEmpty);
      expect(d.coverage.filesTotal, greaterThan(0));
      expect(d.dependencies.rows, isNotEmpty);
      expect(
        d.dependencies.rows.every(
          (r) => r.manifest == null && r.id == null && r.visibility == 'public',
        ),
        isTrue,
      );
      expect(d.runtimes, isNotEmpty);
      expect(d.runtimes.every((r) => r.manifest == null), isTrue);
      final counted = d.dependencies.byVisibility.values.fold(
        0,
        (a, b) => a + b,
      );
      expect(
        counted,
        greaterThan(d.dependencies.rows.length),
        reason: 'declarations of non-public coordinates are only counted',
      );
    });
  });

  group('secrets are counts', () {
    test('a value or snippet a report happens to carry is never read', () {
      final json = raw('secrets-planted-hashed');
      final kinds = (json['secrets'] as Map)['kinds'] as Map<String, Object?>;
      final first = kinds.values.first as Map<String, Object?>;
      first['value'] = 'LEAKED-VALUE-1';
      first['sample'] = 'LEAKED-SAMPLE-2';
      first['location'] = 'config/app.yml:3';
      (json['secrets'] as Map<String, Object?>)['snippets'] = ['LEAKED-3'];
      final d = ReportDetails.parse(
        Uint8List.fromList(utf8.encode(jsonEncode(json))),
      );
      expect(d.secrets.total, (json['secrets'] as Map)['total']);
      expect(d.secrets.kinds, isNotEmpty);
    });
  });

  group('malformed reports', () {
    test('a missing section is a FormatException', () {
      final json = raw('touchpoints-java-hashed')..remove('touchpoints');
      expect(
        () => ReportDetails.parse(
          Uint8List.fromList(utf8.encode(jsonEncode(json))),
        ),
        throwsFormatException,
      );
    });

    test('an unknown privacy level is a FormatException', () {
      final json = raw('touchpoints-java-hashed');
      (json['meta'] as Map<String, Object?>)['privacy'] = 'secret';
      expect(
        () => ReportDetails.parse(
          Uint8List.fromList(utf8.encode(jsonEncode(json))),
        ),
        throwsFormatException,
      );
    });

    test('a file that is not JSON is a FormatException', () {
      expect(
        () => ReportDetails.parse(Uint8List.fromList(utf8.encode('nope'))),
        throwsFormatException,
      );
    });
  });

  group('JsonSections', () {
    test('decodes every top-level member like jsonDecode does', () {
      for (final name in detailsReportNames) {
        final expected = raw(name);
        final sections = JsonSections.scan(detailsReportBytes(name));
        for (final key in expected.keys) {
          expect(sections.decode(key), expected[key], reason: '$name $key');
        }
        expect(sections.decode('no_such_section'), isNull);
      }
    });

    test('is not fooled by braces, quotes and multi-byte text in strings', () {
      const text =
          '{ "a" : "}{\\"]" , "日本語}": [1, {"k": "\\\\"}], "z":\n null,'
          ' "n": -1.5e3 , "t":true}';
      final sections = JsonSections.scan(Uint8List.fromList(utf8.encode(text)));
      expect(sections.decode('a'), '}{"]');
      expect(sections.decode('日本語}'), [
        1,
        {'k': '\\'},
      ]);
      expect(sections.decode('z'), isNull);
      expect(sections.decode('n'), -1500.0);
      expect(sections.decode('t'), true);
    });

    test('rejects anything but an object', () {
      expect(
        () => JsonSections.scan(Uint8List.fromList(utf8.encode('[1]'))),
        throwsFormatException,
      );
      expect(
        () => JsonSections.scan(Uint8List.fromList(utf8.encode('{"a": [1'))),
        throwsFormatException,
      );
    });
  });

  group('DetailsWorker', () {
    test('parses off the isolate and returns matching row indices', () async {
      final path = detailsReportPath('maven-springboot-plain');
      final worker = await DetailsWorker.start(path);
      addTearDown(worker.dispose);
      final d = worker.details;
      expect(d.dependencies.rows, isNotEmpty);

      final jackson = await worker.filter(DetailsTable.dependencies, 'JACKSON');
      expect(jackson, isNotEmpty);
      expect([
        for (final i in jackson) d.dependencies.rows[i].name,
      ], everyElement(contains('jackson')));
      final expected = [
        for (var i = 0; i < d.dependencies.rows.length; i++)
          if ((d.dependencies.rows[i].name ?? '').contains('jackson')) i,
      ];
      expect(jackson.toList(), expected);

      final none = await worker.filter(
        DetailsTable.coverage,
        'no-such-file-zzz',
      );
      expect(none, isEmpty);
      final all = await worker.filter(DetailsTable.runtimes, '  ');
      expect(all, hasLength(d.runtimes.length));
    });

    // The hint says the search covers "the items shown", so what a search
    // matches is what the table shows, no more and no less.
    group('the dependency search covers what the table shows', () {
      for (final name in detailsReportNames) {
        test(name, () async {
          final worker = await DetailsWorker.start(detailsReportPath(name));
          addTearDown(worker.dispose);
          final rows = worker.details.dependencies.rows;
          for (var i = 0; i < rows.length; i++) {
            final r = rows[i];
            for (final shown in [
              r.name ?? r.id,
              r.role,
              r.scope,
              r.version.status,
              r.version.value,
              r.version.min,
              r.version.max,
              r.buildSystem,
              r.manifest,
            ].nonNulls) {
              final found = await worker.filter(
                DetailsTable.dependencies,
                shown,
              );
              expect(found, contains(i), reason: 'row $i, "$shown"');
            }
          }
        });
      }

      test('visibility and system are not searched', () async {
        final dir = Directory.systemTemp.createTempSync('details-search');
        addTearDown(() => dir.deleteSync(recursive: true));
        final report = raw('maven-springboot-plain');
        final deps = (report['dependencies']! as Map)['dependencies']! as List;
        final coordinate = (deps.first as Map)['coordinate']! as Map;
        coordinate['visibility'] = 'zz-visibility-only';
        coordinate['system'] = 'zz-system-only';
        final file = File('${dir.path}/report.json')
          ..writeAsStringSync(jsonEncode(report));
        final worker = await DetailsWorker.start(file.path);
        addTearDown(worker.dispose);
        for (final hidden in ['zz-visibility-only', 'zz-system-only']) {
          expect(
            await worker.filter(DetailsTable.dependencies, hidden),
            isEmpty,
            reason: hidden,
          );
        }
        final name = worker.details.dependencies.rows.first.name!;
        expect(
          await worker.filter(DetailsTable.dependencies, name),
          contains(0),
        );
      });
    });

    test('starting and disposing a worker leaves no port open', () async {
      // An open ReceivePort keeps a Dart process alive, so a process that
      // starts a worker, disposes it and returns must exit by itself.
      final result = await Process.run('dart', [
        'run',
        '--packages=.dart_tool/package_config.json',
        'tool/worker_exit_check.dart',
        detailsReportPath('maven-springboot-plain'),
      ]).timeout(const Duration(seconds: 60));
      expect(result.exitCode, 0, reason: '${result.stderr}');
      expect(result.stdout, contains('disposed'));
    }, timeout: const Timeout(Duration(seconds: 90)));

    test('a broken report fails with its parse error', () async {
      final dir = Directory.systemTemp.createTempSync('details-worker');
      addTearDown(() => dir.deleteSync(recursive: true));
      final file = File('${dir.path}/bad.json')
        ..writeAsStringSync('{"meta": 1}');
      await expectLater(
        DetailsWorker.start(file.path),
        throwsA(isA<FormatException>()),
      );
    });
  });
}
