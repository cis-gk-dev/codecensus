import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_failure.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

import 'support.dart';

Map<String, Object?> section(Map<String, Object?> report, String key) =>
    report[key]! as Map<String, Object?>;

int total(Map<String, int> counts) => counts.values.fold(0, (a, b) => a + b);

void main() {
  for (final name in reportNames) {
    test('$name: the summary equals the report inventory and coverage', () {
      final raw = loadReport(name);
      final coverage = section(raw, 'coverage');
      final inventory = section(raw, 'inventory');
      final summary = ReportSummary.fromJson(raw);

      expect(summary.filesTotal, coverage['files_total']);
      expect(summary.parsed, coverage['parsed']);
      expect(summary.countedOnly, coverage['counted_only']);
      expect(summary.skipped, coverage['skipped']);
      expect(summary.failed, coverage['failed']);
      expect(summary.unreadableDirectories, coverage['unreadable_directories']);

      InventoryTotals counts(Object? json) =>
          InventoryTotals.fromJson(json! as Map<String, Object?>);
      expect(summary.inventoryTotals, counts(inventory['totals']));
      expect(summary.generated, counts(inventory['generated']));
      expect(summary.vendored, counts(inventory['vendored']));
      final languages = inventory['languages']! as Map<String, Object?>;
      expect(summary.languages, [
        for (final e in languages.entries)
          LanguageCounts(e.key, counts(e.value)),
      ]);
    });

    test('$name: every file is counted once, as the schema promises', () {
      final s = loadSummary(name);
      expect(
        s.parsed + s.countedOnly + total(s.skipped) + total(s.failed),
        s.filesTotal,
      );
    });

    test('$name: first-party languages add up to the first-party totals', () {
      final s = loadSummary(name);
      expect(
        s.languages.fold(0, (a, l) => a + l.counts.files),
        s.inventoryTotals.files,
      );
      expect(
        s.languages.fold(0, (a, l) => a + l.counts.code),
        s.inventoryTotals.code,
      );
    });
  }

  test('lines of code are the programming kind, not the totals', () {
    final json = loadReport('mixed-small');
    final inventory = section(json, 'inventory');
    inventory['kinds'] = {
      'programming': {'files': 2, 'code': 10, 'comments': 1, 'blanks': 0},
      'data': {'files': 1, 'code': 90, 'comments': 0, 'blanks': 0},
      'prose': {'files': 1, 'code': 0, 'comments': 40, 'blanks': 2},
    };
    final s = ReportSummary.fromJson(json);

    expect(s.linesOfCode.code, 10);
    expect(s.linesOfCodeIsProgrammingOnly, isTrue);
    expect(s.kinds!.keys, ['programming', 'data', 'prose']);
    expect(s.inventoryTotals.code, isNot(10), reason: 'totals are unchanged');
  });

  test(
    'a report with kinds but no programming file has zero lines of code',
    () {
      final json = loadReport('mixed-small');
      section(json, 'inventory')['kinds'] = {
        'data': {'files': 1, 'code': 90, 'comments': 0, 'blanks': 0},
      };
      final s = ReportSummary.fromJson(json);

      expect(s.linesOfCode, InventoryTotals.zero);
    },
  );

  test('a report older than schema 0.26.0 falls back to the totals', () {
    final json = loadReport('mixed-small');
    section(json, 'inventory').remove('kinds');
    final s = ReportSummary.fromJson(json);

    expect(s.kinds, isNull);
    expect(s.linesOfCode, s.inventoryTotals);
    expect(s.linesOfCodeIsProgrammingOnly, isFalse);
  });

  test('the generated fixtures carry kinds that add up to the totals', () {
    for (final name in reportNames) {
      final s = loadSummary(name);
      expect(s.kinds, isNotNull, reason: name);
      expect(
        s.kinds!.values.fold(0, (a, c) => a + c.code),
        s.inventoryTotals.code,
        reason: name,
      );
    }
  });

  test('the omissions report has generated, vendored, skipped and failed', () {
    final s = loadSummary('omissions');
    expect(s.generated.files, greaterThan(0));
    expect(s.vendored.files, greaterThan(0));
    expect(s.skipped.keys, containsAll(['binary', 'symlink', 'oversized']));
    expect(s.failed, {'io': 1});
  });

  test('the Japanese fixture parses', () {
    final s = loadSummary('locale-japanese');
    expect(s.languages, isNotEmpty);
    expect(s.privacy, Privacy.hashed);
  });

  test('keeps a reason key it does not know', () {
    final report = loadReport('omissions');
    section(report, 'coverage')['skipped'] = {'quantum': 2};
    expect(ReportSummary.fromJson(report).skipped, {'quantum': 2});
  });

  for (final missing in [
    ['coverage', 'files_total'],
    ['coverage', 'skipped'],
    ['inventory', 'generated'],
    ['inventory', 'languages'],
  ]) {
    test('rejects a report without ${missing.join('.')}', () {
      final report = loadReport('omissions');
      section(report, missing[0]).remove(missing[1]);
      expect(() => ReportSummary.fromJson(report), throwsFormatException);
    });
  }

  test('rejects a reason count that is not an integer', () {
    final report = loadReport('omissions');
    section(report, 'coverage')['failed'] = {'io': 'many'};
    expect(() => ReportSummary.fromJson(report), throwsFormatException);
  });

  test('rejects an unknown privacy level', () {
    final report = loadReport('omissions');
    section(report, 'meta')['privacy'] = 'secret';
    expect(() => ReportSummary.fromJson(report), throwsFormatException);
  });

  group('readReportSummary', () {
    late Directory temp;

    setUp(() => temp = Directory.systemTemp.createTempSync('report-test-'));
    tearDown(() => temp.deleteSync(recursive: true));

    /// Writes [report] and, unless [html] is false, the HTML beside it.
    File write(Map<String, Object?> report, {bool html = true}) {
      if (html) {
        File(p.join(temp.path, reportHtmlFileName)).writeAsStringSync('<html>');
      }
      return File(p.join(temp.path, reportJsonFileName))
        ..writeAsStringSync(jsonEncode(report));
    }

    Matcher problem(ScanFailureKind kind) =>
        throwsA(isA<ReportProblem>().having((e) => e.kind, 'kind', kind));

    test('parses a report file', () async {
      final summary = await readReportSummary(
        write(loadReport('omissions')).path,
      );
      expect(summary.filesTotal, loadSummary('omissions').filesTotal);
    });

    test('loads a report with an unknown top-level field', () async {
      final report = loadReport('omissions')..['future_section'] = {'a': 1};
      section(report, 'meta')['future_meta_field'] = [1, 2];
      final summary = await readReportSummary(write(report).path);
      expect(summary.filesTotal, loadSummary('omissions').filesTotal);
    });

    test('loads a report with the sections it does not read removed', () async {
      // The full schema also lists these top-level sections; the summary
      // reads only meta, coverage and inventory.
      const others = [
        'tokens',
        'metrics',
        'graph',
        'dependencies',
        'runtimes',
        'ecosystems',
        'clones',
        'git',
        'invisible_logic',
        'tests',
        'text',
        'secrets',
        'touchpoints',
        'infra',
      ];
      final report = <String, Object?>{
        for (final key in ['meta', 'coverage', 'inventory'])
          key: loadReport('omissions')[key],
        for (final key in others) key: {'present': true},
      };
      final withSections = await readReportSummary(write(report).path);
      others.forEach(report.remove);
      final without = await readReportSummary(write(report).path);
      expect(without.filesTotal, withSections.filesTotal);
      expect(without.languages, withSections.languages);
    });

    test('a newer minor version of the schema loads', () async {
      final report = loadReport('omissions');
      section(report, 'meta')['schema_version'] = '0.99.3';
      final summary = await readReportSummary(write(report).path);
      expect(summary.schemaVersion, '0.99.3');
    });

    test('a different major version is incompatible, not unreadable', () async {
      final report = loadReport('omissions');
      section(report, 'meta')['schema_version'] = '1.0.0';
      // Another major may change the shape, so the parse must not run.
      section(report, 'coverage').remove('files_total');
      await expectLater(
        readReportSummary(write(report).path),
        problem(ScanFailureKind.reportIncompatible),
      );
    });

    test('a schema_version that is not a version is incompatible', () async {
      final report = loadReport('omissions');
      section(report, 'meta')['schema_version'] = 'latest';
      await expectLater(
        readReportSummary(write(report).path),
        problem(ScanFailureKind.reportIncompatible),
      );
    });

    test('throws on malformed JSON', () async {
      File(p.join(temp.path, reportHtmlFileName)).writeAsStringSync('<html>');
      final file = File(p.join(temp.path, reportJsonFileName))
        ..writeAsStringSync('{ not json');
      await expectLater(readReportSummary(file.path), throwsFormatException);
    });

    test('a report without meta is unreadable, not incompatible', () async {
      final report = loadReport('omissions')..remove('meta');
      await expectLater(
        readReportSummary(write(report).path),
        throwsFormatException,
      );
    });

    test('a missing JSON file is a missing report', () async {
      File(p.join(temp.path, reportHtmlFileName)).writeAsStringSync('<html>');
      await expectLater(
        readReportSummary(p.join(temp.path, reportJsonFileName)),
        problem(ScanFailureKind.reportMissing),
      );
    });

    test('a missing HTML file is a missing report', () async {
      await expectLater(
        readReportSummary(write(loadReport('omissions'), html: false).path),
        problem(ScanFailureKind.reportMissing),
      );
    });
  });

  group('schema version', () {
    test('supported versions share the supported major', () {
      expect(isSupportedSchemaVersion('0.20.0'), isTrue);
      expect(isSupportedSchemaVersion('0.0.1'), isTrue);
      expect(isSupportedSchemaVersion('0.20.0-rc1'), isTrue);
      expect(isSupportedSchemaVersion('1.0.0'), isFalse);
      expect(isSupportedSchemaVersion('10.0.0'), isFalse);
      expect(isSupportedSchemaVersion('0.20'), isFalse);
      expect(isSupportedSchemaVersion(''), isFalse);
      expect(isSupportedSchemaVersion('v0.20.0'), isFalse);
    });

    test('the repository schema has the supported major version', () {
      final schema = jsonDecode(
        File(p.join('..', 'schema', 'codecensus-report.schema.json'))
            .readAsStringSync(),
      ) as Map<String, Object?>;
      final id = schema[r'$id']! as String;
      final version = RegExp(r'/schemas/([^/]+)/').firstMatch(id)!.group(1)!;
      expect(isSupportedSchemaVersion(version), isTrue, reason: id);
      expect(version.split('.').first, '$supportedSchemaMajor');
    });
  });

  group('verifyPrivacy', () {
    test('passes the requested level and rejects any other', () {
      final summary = loadSummary('omissions'); // hashed
      verifyPrivacy(summary, Privacy.hashed);
      for (final other in [Privacy.aggregate, Privacy.plain]) {
        expect(
          () => verifyPrivacy(summary, other),
          throwsA(
            isA<ReportProblem>().having(
              (e) => e.kind,
              'kind',
              ScanFailureKind.privacyMismatch,
            ),
          ),
        );
      }
    });
  });
}
