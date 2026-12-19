// The Japanese ARB file is the source and the template. The English file must
// say the same things, so it has exactly the same keys and the same
// placeholders, and the generated Dart files must be up to date with both.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

String rawArb(String language) =>
    File('lib/l10n/app_$language.arb').readAsStringSync();

Map<String, Object?> arb(String language) =>
    jsonDecode(rawArb(language)) as Map<String, Object?>;

/// The message keys: everything but `@@locale` and the `@key` metadata.
Set<String> messageKeys(Map<String, Object?> file) =>
    file.keys.where((k) => !k.startsWith('@')).toSet();

/// Placeholder names a message uses, plain (`{count}`) or as the first part
/// of a plural (`{count, plural, ...}`).
Set<String> usedPlaceholders(String message) => {
  for (final m in RegExp(r'\{(\w+)(?:\}|,)').allMatches(message)) m.group(1)!,
};

Map<String, Object?> declaredPlaceholders(Map<String, Object?> file, String k) {
  final meta = file['@$k'] as Map<String, Object?>?;
  return (meta?['placeholders'] as Map<String, Object?>?) ?? {};
}

void main() {
  final ja = arb('ja');
  final en = arb('en');

  test('the locales are named as their files are', () {
    expect(ja['@@locale'], 'ja');
    expect(en['@@locale'], 'en');
  });

  test('a key in one file is in the other', () {
    expect(
      messageKeys(en).difference(messageKeys(ja)),
      isEmpty,
      reason: 'in app_en.arb only',
    );
    expect(
      messageKeys(ja).difference(messageKeys(en)),
      isEmpty,
      reason: 'in app_ja.arb only',
    );
  });

  for (final language in ['ja', 'en']) {
    test('app_$language.arb has no key twice', () {
      final seen = <String>{};
      for (final m in RegExp(
        r'^  "([^"]+)":',
        multiLine: true,
      ).allMatches(rawArb(language))) {
        expect(seen.add(m.group(1)!), isTrue, reason: m.group(1));
      }
    });
  }

  test('the template holds the metadata; the English file holds none', () {
    expect(
      en.keys.where((k) => k.startsWith('@') && k != '@@locale'),
      isEmpty,
      reason: 'placeholders are declared once, in app_ja.arb',
    );
  });

  test('every message uses the placeholders its key declares, in both', () {
    for (final key in messageKeys(ja)) {
      final declared = declaredPlaceholders(ja, key).keys.toSet();
      expect(usedPlaceholders(ja[key]! as String), declared, reason: 'ja $key');
      expect(usedPlaceholders(en[key]! as String), declared, reason: 'en $key');
    }
  });

  test('a declared placeholder has a type, and a metadata entry has a key', () {
    for (final k in ja.keys.where(
      (k) => k.startsWith('@') && k != '@@locale',
    )) {
      expect(ja.containsKey(k.substring(1)), isTrue, reason: k);
      for (final p in declaredPlaceholders(ja, k.substring(1)).values) {
        expect((p! as Map)['type'], isNotNull, reason: k);
      }
    }
  });

  test('no English message is empty, or holds Japanese', () {
    final japanese = RegExp(r'[぀-ヿ㐀-鿿]');
    for (final key in messageKeys(en)) {
      final text = en[key]! as String;
      expect(text.trim(), isNotEmpty, reason: key);
      expect(japanese.hasMatch(text), isFalse, reason: '$key: $text');
    }
  });

  test('braces are balanced in every message', () {
    for (final (name, file) in [('ja', ja), ('en', en)]) {
      for (final key in messageKeys(file)) {
        var depth = 0;
        for (final c in (file[key]! as String).split('')) {
          if (c == '{') depth++;
          if (c == '}') depth--;
          expect(depth, greaterThanOrEqualTo(0), reason: '$name $key');
        }
        expect(depth, 0, reason: '$name $key');
      }
    }
  });

  test('the generated localizations hold every key', () {
    final generated = File('lib/l10n/app_localizations.dart')
        .readAsStringSync();
    for (final key in messageKeys(ja)) {
      expect(
        RegExp('String (get $key;|$key\\()').hasMatch(generated),
        isTrue,
        reason: '$key is not in app_localizations.dart; run flutter gen-l10n',
      );
    }
    expect(File('lib/l10n/app_localizations_en.dart').existsSync(), isTrue);
  });
}
