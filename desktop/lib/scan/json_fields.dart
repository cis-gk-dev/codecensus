/// Typed reads of decoded JSON. A missing or mistyped field throws
/// [FormatException], so a report that does not match the schema is an
/// error, not a blank.
Map<String, Object?> jsonObject(Object? value, String name) {
  if (value is Map<String, Object?>) return value;
  throw FormatException('$name is not an object');
}

List<Object?> jsonList(Object? value, String name) {
  if (value is List<Object?>) return value;
  throw FormatException('$name is not an array');
}

String jsonString(Map<String, Object?> object, String key) {
  final value = object[key];
  if (value is String) return value;
  throw FormatException('$key is not a string');
}

/// The string at [key], or null when it is absent or `null`.
String? jsonStringOrNull(Map<String, Object?> object, String key) {
  final value = object[key];
  if (value == null) return null;
  if (value is String) return value;
  throw FormatException('$key is not a string');
}

int jsonInt(Map<String, Object?> object, String key) {
  final value = object[key];
  if (value is int) return value;
  throw FormatException('$key is not an integer');
}

Map<String, int> jsonCounts(Object? value, String name) {
  final object = jsonObject(value, name);
  return {for (final key in object.keys) key: jsonInt(object, key)};
}
