import 'dart:convert';
import 'dart:typed_data';

/// Where each top-level member of a JSON object sits in its bytes.
///
/// A report's `graph`, `metrics`, `tokens` and `inventory` sections are most
/// of a large file and the details view reads none of them. Finding the
/// member boundaries is one pass over the bytes with no allocation, so the
/// view decodes only the members it shows.
class JsonSections {
  JsonSections._(this._bytes, this._ranges);

  /// Scans [bytes], which must hold a JSON object. Throws [FormatException]
  /// when they do not.
  factory JsonSections.scan(Uint8List bytes) {
    final ranges = <String, (int, int)>{};
    var i = _skipSpace(bytes, 0);
    if (i >= bytes.length || bytes[i] != _openBrace) {
      throw const FormatException('report is not a JSON object');
    }
    i++;
    while (true) {
      i = _skipSpace(bytes, i);
      if (i >= bytes.length) throw const FormatException('unterminated object');
      if (bytes[i] == _closeBrace) return JsonSections._(bytes, ranges);
      if (bytes[i] == _comma) {
        i++;
        continue;
      }
      if (bytes[i] != _quote) throw const FormatException('expected a key');
      final keyEnd = _endOfString(bytes, i);
      final key = jsonDecode(utf8.decode(bytes.sublist(i, keyEnd))) as String;
      i = _skipSpace(bytes, keyEnd);
      if (i >= bytes.length || bytes[i] != _colon) {
        throw const FormatException('expected ":" after a key');
      }
      final start = _skipSpace(bytes, i + 1);
      final end = _endOfValue(bytes, start);
      ranges[key] = (start, end);
      i = end;
    }
  }

  final Uint8List _bytes;
  final Map<String, (int, int)> _ranges;

  /// The decoded member [key], or null when the object has none.
  Object? decode(String key) {
    final range = _ranges[key];
    if (range == null) return null;
    return const Utf8Decoder()
        .fuse(const JsonDecoder())
        .convert(Uint8List.sublistView(_bytes, range.$1, range.$2));
  }

  static const _quote = 0x22;
  static const _backslash = 0x5c;
  static const _comma = 0x2c;
  static const _colon = 0x3a;
  static const _openBrace = 0x7b;
  static const _closeBrace = 0x7d;
  static const _openBracket = 0x5b;
  static const _closeBracket = 0x5d;

  static int _skipSpace(Uint8List b, int i) {
    while (i < b.length &&
        (b[i] == 0x20 || b[i] == 0x0a || b[i] == 0x0d || b[i] == 0x09)) {
      i++;
    }
    return i;
  }

  /// The index after the string that starts at [i] (a quote).
  static int _endOfString(Uint8List b, int i) {
    i++;
    while (i < b.length) {
      final c = b[i];
      if (c == _backslash) {
        i += 2;
      } else if (c == _quote) {
        return i + 1;
      } else {
        i++;
      }
    }
    throw const FormatException('unterminated string');
  }

  /// The index after the value that starts at [i]. Bytes of multi-byte UTF-8
  /// characters are all 0x80 or above, so they never read as structure.
  static int _endOfValue(Uint8List b, int i) {
    if (i >= b.length) throw const FormatException('missing value');
    if (b[i] == _quote) return _endOfString(b, i);
    if (b[i] != _openBrace && b[i] != _openBracket) {
      while (i < b.length &&
          b[i] != _comma &&
          b[i] != _closeBrace &&
          b[i] != _closeBracket &&
          b[i] != 0x20 &&
          b[i] != 0x0a &&
          b[i] != 0x0d &&
          b[i] != 0x09) {
        i++;
      }
      return i;
    }
    var depth = 0;
    while (i < b.length) {
      final c = b[i];
      if (c == _quote) {
        i = _endOfString(b, i);
        continue;
      }
      if (c == _openBrace || c == _openBracket) depth++;
      if (c == _closeBrace || c == _closeBracket) {
        depth--;
        if (depth == 0) return i + 1;
      }
      i++;
    }
    throw const FormatException('unterminated value');
  }
}
