import 'dart:io';

/// How identifiers appear in the report. `cliValue` is the scanner's
/// `--privacy` value.
enum Privacy {
  aggregate('aggregate'),
  hashed('hashed'),
  plain('plain');

  const Privacy(this.cliValue);

  final String cliValue;

  static Privacy fromCliValue(String value) => Privacy.values.firstWhere(
    (p) => p.cliValue == value,
    orElse: () => throw FormatException('unknown privacy level: $value'),
  );
}

/// One scan: the folder to read, a fresh folder for the two report files,
/// and the privacy level.
class ScanRequest {
  const ScanRequest({
    required this.input,
    required this.outDir,
    this.privacy = Privacy.hashed,
  });

  final Directory input;
  final Directory outDir;
  final Privacy privacy;
}
