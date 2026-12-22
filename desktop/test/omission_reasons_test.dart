import 'dart:convert';
import 'dart:io';

import 'package:codecensus_desktop/l10n/app_localizations_ja.dart';
import 'package:codecensus_desktop/ui/omission_reasons.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

/// The values of a closed enum in the report schema: `enum` lists and
/// `const` entries, which is how schemars writes documented variants.
Set<String> schemaValues(String definition) {
  final schema = jsonDecode(
    File(p.join('..', 'schema', 'codecensus-report.schema.json'))
        .readAsStringSync(),
  ) as Map<String, Object?>;
  final defs = schema[r'$defs']! as Map<String, Object?>;
  final entries = (defs[definition]! as Map<String, Object?>)['oneOf']!;
  return {
    for (final entry in entries as List<Object?>) ...[
      if ((entry! as Map)['enum'] case final List<Object?> values)
        ...values.cast<String>(),
      if ((entry as Map)['const'] case final String value) value,
    ],
  };
}

void main() {
  final l10n = AppLocalizationsJa();

  test('every SkipReason and FailureKind in the schema has an explanation', () {
    final skip = schemaValues('SkipReason');
    final failure = schemaValues('FailureKind');
    expect(skip, {
      'binary',
      'oversized',
      'minified',
      'symlink',
      'special',
      'excluded',
      'gitignored',
      'nested_repository',
    });
    expect(failure, {'io', 'parse', 'internal'});
    expect(knownReasons, {
      for (final key in skip) (OmissionKind.skipped, key),
      for (final key in failure) (OmissionKind.failed, key),
    });
    for (final (kind, key) in knownReasons) {
      final text = explainReason(l10n, kind, key);
      expect(text.label, isNot(key), reason: key);
      expect(text.explanation, isNotEmpty, reason: key);
      expect(text.explanation, isNot(l10n.reasonUnknownExplanation));
    }
  });

  test('an unknown key shows itself with the generic explanation', () {
    for (final kind in OmissionKind.values) {
      final text = explainReason(l10n, kind, 'quantum');
      expect(text.label, 'quantum');
      expect(text.explanation, l10n.reasonUnknownExplanation);
    }
  });

  test('a known key under the other kind is unknown', () {
    expect(
      explainReason(l10n, OmissionKind.failed, 'binary').explanation,
      l10n.reasonUnknownExplanation,
    );
  });
}
