import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

Map<String, Object?> sampleReport() => {
  'meta': {
    'collector_version': '0.1.0',
    'schema_version': '0.20.0',
    'privacy': 'hashed',
    'generated_at': '2026-12-18T22:37:09Z',
  },
  'coverage': {'files_total': 3, 'parsed': 2},
  'inventory': {
    'totals': {'files': 3, 'code': 15, 'comments': 5, 'blanks': 3},
    'languages': <Object?>[],
  },
  'tokens': {'future_section': true},
};

void main() {
  test('reads the fields the screen shows and ignores the rest', () {
    final summary = ReportSummary.fromJson(sampleReport());
    expect(summary.collectorVersion, '0.1.0');
    expect(summary.schemaVersion, '0.20.0');
    expect(summary.privacy, Privacy.hashed);
    expect(summary.filesTotal, 3);
    expect(
      summary.inventoryTotals,
      const InventoryTotals(files: 3, code: 15, comments: 5, blanks: 3),
    );
  });

  test('rejects a report without coverage.files_total', () {
    final report = sampleReport();
    (report['coverage']! as Map).remove('files_total');
    expect(() => ReportSummary.fromJson(report), throwsFormatException);
  });

  test('rejects an unknown privacy level', () {
    final report = sampleReport();
    (report['meta']! as Map)['privacy'] = 'secret';
    expect(() => ReportSummary.fromJson(report), throwsFormatException);
  });

  group('readReportSummary', () {
    late Directory temp;

    setUp(() => temp = Directory.systemTemp.createTempSync('report-test-'));
    tearDown(() => temp.deleteSync(recursive: true));

    test('parses a report file', () async {
      final file = File(p.join(temp.path, 'report.json'))
        ..writeAsStringSync(jsonEncode(sampleReport()));
      final summary = await readReportSummary(file.path);
      expect(summary.filesTotal, 3);
    });

    test('throws on malformed JSON', () async {
      final file = File(p.join(temp.path, 'report.json'))
        ..writeAsStringSync('{ not json');
      await expectLater(readReportSummary(file.path), throwsFormatException);
    });

    test('throws when the file is missing', () async {
      await expectLater(
        readReportSummary(p.join(temp.path, 'nope.json')),
        throwsA(isA<FileSystemException>()),
      );
    });
  });
}
