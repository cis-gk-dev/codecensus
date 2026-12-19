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
/// the privacy level, and whether the user confirmed a `plain` scan.
///
/// [confirmPlain] is true only for the one scan the user confirmed; the
/// scanner refuses `plain` without it. Nothing keeps it for a later scan.
class ScanRequest {
  const ScanRequest({
    required this.input,
    required this.outDir,
    this.privacy = Privacy.hashed,
    this.confirmPlain = false,
  }) : assert(
         !confirmPlain || privacy == Privacy.plain,
         'only a plain scan has a confirmation',
       );

  final Directory input;
  final Directory outDir;
  final Privacy privacy;
  final bool confirmPlain;
}
