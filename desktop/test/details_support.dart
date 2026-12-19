import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

/// Complete scanner reports under `test/data/details`: three fixtures at each
/// privacy level. `tool/gen_details_reports.sh` regenerates them.
const detailsFixtures = [
  'touchpoints-java',
  'maven-springboot',
  'secrets-planted',
];
const detailsPrivacies = ['aggregate', 'hashed', 'plain'];

final detailsReportNames = [
  for (final f in detailsFixtures)
    for (final privacy in detailsPrivacies) '$f-$privacy',
];

String detailsReportPath(String name) =>
    p.absolute('test', 'data', 'details', '$name.json');

Uint8List detailsReportBytes(String name) =>
    File(detailsReportPath(name)).readAsBytesSync();

Map<String, Object?> detailsReportRaw(String name) =>
    jsonDecode(utf8.decode(detailsReportBytes(name))) as Map<String, Object?>;

/// A folder with [reportBytes] as its `codecensus-report.json`.
Directory outDirWith(List<int> reportBytes) {
  final dir = Directory.systemTemp.createTempSync('details-view');
  addTearDown(() => dir.deleteSync(recursive: true));
  File(p.join(dir.path, 'codecensus-report.json'))
      .writeAsBytesSync(reportBytes);
  File(p.join(dir.path, 'codecensus-report.html')).writeAsStringSync('<html>');
  return dir;
}

/// Runs real isolates, which fake time does not wait for.
Future<void> pumpUntil(WidgetTester tester, Finder finder) async {
  for (var i = 0; i < 500; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 10)),
    );
    await tester.pump();
    if (finder.evaluate().isNotEmpty) return;
  }
  fail('never found $finder');
}
