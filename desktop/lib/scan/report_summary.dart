import 'dart:convert';
import 'dart:io';
import 'dart:isolate';

import 'package:path/path.dart' as p;

import 'scan_failure.dart';
import 'scan_request.dart';
import 'scanner_process.dart';

/// The `meta.schema_version` major version this app reads. The schema is
/// semver and minor versions only add fields (`SCHEMA_VERSION` in
/// `src/report.rs`), so a newer minor still loads and any other major does
/// not. A test ties this to the schema file in the repository.
const supportedSchemaMajor = 0;

/// True when [version] is `<major>.<minor>.<patch>` with the supported major.
bool isSupportedSchemaVersion(String version) {
  final match = RegExp(r'^(\d+)\.\d+\.\d+').firstMatch(version);
  return match != null && int.parse(match.group(1)!) == supportedSchemaMajor;
}

/// A report the app refuses to show, with the reason. Anything else thrown
/// while reading a report (a [FormatException] for JSON the app cannot read)
/// counts as [ScanFailureKind.reportUnreadable].
class ReportProblem implements Exception {
  const ReportProblem(this.kind);

  final ScanFailureKind kind;

  @override
  String toString() => 'ReportProblem($kind)';
}

/// Throws [ReportProblem] unless the report holds the privacy level the app
/// asked the scanner for. A report with other identifiers than the user chose
/// is never shown.
void verifyPrivacy(ReportSummary summary, Privacy requested) {
  if (summary.privacy != requested) {
    throw const ReportProblem(ScanFailureKind.privacyMismatch);
  }
}

/// File and line counts, as the report's `LineCounts` plus a file count.
class InventoryTotals {
  const InventoryTotals({
    required this.files,
    required this.code,
    required this.comments,
    required this.blanks,
  });

  factory InventoryTotals.fromJson(Map<String, Object?> json) =>
      InventoryTotals(
        files: _int(json, 'files'),
        code: _int(json, 'code'),
        comments: _int(json, 'comments'),
        blanks: _int(json, 'blanks'),
      );

  final int files;
  final int code;
  final int comments;
  final int blanks;

  @override
  bool operator ==(Object other) =>
      other is InventoryTotals &&
      other.files == files &&
      other.code == code &&
      other.comments == comments &&
      other.blanks == blanks;

  @override
  int get hashCode => Object.hash(files, code, comments, blanks);
}

/// One language's first-party counts, as the report lists them.
class LanguageCounts {
  const LanguageCounts(this.language, this.counts);

  final String language;
  final InventoryTotals counts;

  @override
  bool operator ==(Object other) =>
      other is LanguageCounts &&
      other.language == language &&
      other.counts == counts;

  @override
  int get hashCode => Object.hash(language, counts);
}

/// The fields of `codecensus-report.json` the summary shows. Unknown fields
/// are ignored, a missing or mistyped one throws [FormatException].
///
/// Reason keys in [skipped] and [failed] stay strings: a scanner newer than
/// this app may report a reason the app has no explanation for.
class ReportSummary {
  const ReportSummary({
    required this.collectorVersion,
    required this.schemaVersion,
    required this.privacy,
    required this.filesTotal,
    required this.parsed,
    required this.countedOnly,
    required this.skipped,
    required this.failed,
    required this.unreadableDirectories,
    required this.incompleteFirstParty,
    required this.inventoryTotals,
    required this.languages,
    required this.generated,
    required this.vendored,
  });

  factory ReportSummary.fromJson(Object? json) {
    final root = _object(json, 'report');
    final meta = _object(root['meta'], 'meta');
    final coverage = _object(root['coverage'], 'coverage');
    final inventory = _object(root['inventory'], 'inventory');
    InventoryTotals counts(String key) =>
        InventoryTotals.fromJson(_object(inventory[key], 'inventory.$key'));
    final languages = _object(inventory['languages'], 'inventory.languages');
    return ReportSummary(
      collectorVersion: _string(meta, 'collector_version'),
      schemaVersion: _string(meta, 'schema_version'),
      privacy: Privacy.fromCliValue(_string(meta, 'privacy')),
      filesTotal: _int(coverage, 'files_total'),
      parsed: _int(coverage, 'parsed'),
      countedOnly: _int(coverage, 'counted_only'),
      skipped: _counts(coverage['skipped'], 'coverage.skipped'),
      failed: _counts(coverage['failed'], 'coverage.failed'),
      unreadableDirectories: _int(coverage, 'unreadable_directories'),
      incompleteFirstParty: _int(coverage, 'incomplete_first_party'),
      inventoryTotals: counts('totals'),
      languages: [
        for (final MapEntry(:key, :value) in languages.entries)
          LanguageCounts(
            key,
            InventoryTotals.fromJson(
              _object(value, 'inventory.languages.$key'),
            ),
          ),
      ],
      generated: counts('generated'),
      vendored: counts('vendored'),
    );
  }

  final String collectorVersion;
  final String schemaVersion;
  final Privacy privacy;
  final int filesTotal;

  /// `coverage.parsed`: files an extractor analyzed beyond counting.
  final int parsed;

  /// `coverage.counted_only`: files read and counted, but not analyzed.
  final int countedOnly;

  /// `coverage.skipped` and `coverage.failed`: file counts by reason key.
  final Map<String, int> skipped;
  final Map<String, int> failed;
  final int unreadableDirectories;

  /// `coverage.incomplete_first_party`: first-party files that failed or were
  /// oversized, a subset of [failed] and `skipped.oversized`. With
  /// [unreadableDirectories] it is what makes a scan partial (exit 3).
  final int incompleteFirstParty;

  /// `inventory.totals` and `inventory.languages` cover first-party files
  /// only. [generated] and [vendored] are their own buckets.
  final InventoryTotals inventoryTotals;
  final List<LanguageCounts> languages;
  final InventoryTotals generated;
  final InventoryTotals vendored;
}

/// Reads the report in a separate isolate, so a large report cannot block the
/// UI. Throws [ReportProblem] when the JSON or its sibling HTML report is
/// missing or the schema major version is unsupported, and [FormatException]
/// for JSON the app cannot read.
Future<ReportSummary> readReportSummary(String reportJsonPath) =>
    Isolate.run(() => _readSync(reportJsonPath));

ReportSummary _readSync(String path) {
  final htmlPath = p.join(p.dirname(path), reportHtmlFileName);
  if (!File(path).existsSync() || !File(htmlPath).existsSync()) {
    throw const ReportProblem(ScanFailureKind.reportMissing);
  }
  final json = jsonDecode(File(path).readAsStringSync());
  // Before the full parse: another major may have another shape, and that is
  // an incompatibility, not a damaged file.
  final meta = _object(_object(json, 'report')['meta'], 'meta');
  if (!isSupportedSchemaVersion(_string(meta, 'schema_version'))) {
    throw const ReportProblem(ScanFailureKind.reportIncompatible);
  }
  return ReportSummary.fromJson(json);
}

Map<String, Object?> _object(Object? value, String name) {
  if (value is Map<String, Object?>) return value;
  throw FormatException('$name is not an object');
}

String _string(Map<String, Object?> object, String key) {
  final value = object[key];
  if (value is String) return value;
  throw FormatException('$key is not a string');
}

int _int(Map<String, Object?> object, String key) {
  final value = object[key];
  if (value is int) return value;
  throw FormatException('$key is not an integer');
}

Map<String, int> _counts(Object? value, String name) {
  final object = _object(value, name);
  return {for (final key in object.keys) key: _int(object, key)};
}
