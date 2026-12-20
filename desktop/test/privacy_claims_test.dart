import 'dart:convert';

import 'package:codecensus_desktop/l10n/app_localizations_ja.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:flutter_test/flutter_test.dart';

import 'details_support.dart';

/// The privacy setting tells the user what each level puts in the report. These
/// tests hold those sentences against real scanner reports of
/// `fixtures/maven-springboot` at each level (`tool/gen_details_reports.sh`),
/// under the rules of #9: `hashed` and `aggregate` leak no path segment or
/// name of the fixture, `plain` writes real relative paths and names, and in
/// every level the exact catalog rows of public libraries stay in clear.
final l10n = AppLocalizationsJa();

String reportText(Privacy privacy) =>
    utf8.decode(detailsReportBytes('maven-springboot-${privacy.cliValue}'));

Map<String, Object?> report(Privacy privacy) =>
    detailsReportRaw('maven-springboot-${privacy.cliValue}');

/// Every dependency entry of the report.
List<Map<String, Object?>> dependencies(Privacy privacy) =>
    ((report(privacy)['dependencies']! as Map)['dependencies']! as List)
        .cast<Map<String, Object?>>();

Set<String> versionValues(Privacy privacy) => {
  for (final d in dependencies(privacy))
    if ((d['version']! as Map)['value'] case final String v) v,
};

Set<String> clearNames(Privacy privacy) => {
  for (final d in dependencies(privacy))
    if ((d['coordinate']! as Map)['name'] case final String n) n,
};

/// Names and path segments of the fixture that only its owner would know.
const fixtureNames = [
  'orders-service',
  'orders-core',
  'orders-bom',
  'orders-parent',
  'acme',
  'OrderController',
  'Order.java',
  'billing-sdk',
  'vendorx',
  'maven-springboot',
  'settings.xml',
];

final hex16 = RegExp(r'^[0-9a-f]{16}$');

void main() {
  group('hashed', () {
    final text = reportText(Privacy.hashed);

    test('names are codes: none of the fixture appears', () {
      for (final name in fixtureNames) {
        expect(text, isNot(contains(name)), reason: name);
      }
    });

    test('the example names are in clear, as the text says', () {
      expect(clearNames(Privacy.hashed), contains('jackson-databind'));
      expect(l10n.privacyHashedClear, contains('jackson-databind'));
      expect(versionValues(Privacy.hashed), contains('1.4.0-SNAPSHOT'));
      expect(l10n.privacyHashedClear, contains('1.4.0-SNAPSHOT'));
      expect(l10n.privacyHashedClear, contains('このプロジェクト自身'));
    });

    test('the project\'s own version is on a code-named entry, not a clear '
        'one', () {
      final own = dependencies(Privacy.hashed)
          .where((d) => (d['version']! as Map)['value'] == '1.4.0-SNAPSHOT');
      expect(own, isNotEmpty);
      for (final d in own) {
        final coordinate = d['coordinate']! as Map;
        expect(coordinate['visibility'], 'declared_in_scan');
        expect(coordinate.containsKey('name'), isFalse);
        expect(coordinate['id'], matches(hex16));
      }
    });

    test('in-house libraries are codes with their version in clear', () {
      final inHouse = dependencies(
        Privacy.hashed,
      ).where((d) => (d['coordinate']! as Map)['visibility'] == 'not_public');
      expect(inHouse, isNotEmpty);
      expect(
        inHouse.any((d) => (d['version']! as Map)['value'] == '2.7.3'),
        isTrue,
      );
      for (final d in inHouse) {
        expect((d['coordinate']! as Map)['id'], matches(hex16));
      }
    });

    test('the same name has the same code within one report, as the text '
        'says', () {
      final ids = [
        for (final d in dependencies(Privacy.hashed))
          if ((d['coordinate']! as Map)['id'] case final String id) id,
      ];
      expect(ids.toSet().length, lessThan(ids.length));
      expect(l10n.privacyHashedLinkable, contains('同じレポートの中'));
    });
  });

  group('aggregate', () {
    final text = reportText(Privacy.aggregate);

    test('lists no name of the fixture and no hashed code', () {
      for (final name in fixtureNames) {
        expect(text, isNot(contains(name)), reason: name);
      }
      expect(
        RegExp(r'"[0-9a-f]{16}"').hasMatch(text),
        isFalse,
        reason: 'no identifier at all',
      );
    });

    test('keeps public libraries and their versions, and has no version of '
        'the project itself', () {
      expect(clearNames(Privacy.aggregate), contains('jackson-databind'));
      expect(versionValues(Privacy.aggregate), contains('2.16.1'));
      expect(text, isNot(contains('SNAPSHOT')));
      expect(
        dependencies(Privacy.aggregate)
            .every((d) => (d['coordinate']! as Map)['visibility'] == 'public'),
        isTrue,
      );
      expect(l10n.privacyAggregateClear, contains('jackson-databind'));
    });

    test('counts in-house libraries without naming them', () {
      final summary =
          (report(Privacy.aggregate)['dependencies']! as Map)['summary']!
              as Map;
      final byVisibility = summary['by_visibility']! as Map;
      expect(byVisibility['not_public'], greaterThan(0));
      expect(l10n.privacyAggregateClear, contains('件数だけ'));
    });
  });

  group('plain', () {
    final text = reportText(Privacy.plain);

    test('writes the real relative paths and names the text lists', () {
      for (final name in [
        'orders-core/pom.xml',
        'OrderController',
        'com.acme.platform',
        'acme-commons',
        'billing-sdk',
        '1.4.0-SNAPSHOT',
        'maven-springboot',
      ]) {
        expect(text, contains(name), reason: name);
      }
      for (final kind in ['相対パス', 'フォルダー自身の名前', 'クラス名', '関数名', 'パッケージ名']) {
        expect(l10n.privacyPlainLead, contains(kind), reason: kind);
      }
    });

    test('has no absolute path, so only the relative one is named', () {
      expect(text, isNot(contains('/Users/')));
      expect(text, isNot(contains('/private/')));
    });
  });
}
