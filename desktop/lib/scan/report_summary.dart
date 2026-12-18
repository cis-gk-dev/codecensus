import 'dart:convert';
import 'dart:io';
import 'dart:isolate';

import 'scan_request.dart';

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

/// The few fields of `codecensus-report.json` the skeleton shows. Unknown
/// fields are ignored, a missing or mistyped one throws [FormatException].
class ReportSummary {
  const ReportSummary({
    required this.collectorVersion,
    required this.schemaVersion,
    required this.privacy,
    required this.filesTotal,
    required this.inventoryTotals,
  });

  factory ReportSummary.fromJson(Object? json) {
    final root = _object(json, 'report');
    final meta = _object(root['meta'], 'meta');
    final coverage = _object(root['coverage'], 'coverage');
    final inventory = _object(root['inventory'], 'inventory');
    return ReportSummary(
      collectorVersion: _string(meta, 'collector_version'),
      schemaVersion: _string(meta, 'schema_version'),
      privacy: Privacy.fromCliValue(_string(meta, 'privacy')),
      filesTotal: _int(coverage, 'files_total'),
      inventoryTotals: InventoryTotals.fromJson(
        _object(inventory['totals'], 'inventory.totals'),
      ),
    );
  }

  final String collectorVersion;
  final String schemaVersion;
  final Privacy privacy;
  final int filesTotal;
  final InventoryTotals inventoryTotals;
}

/// Reads and parses the report in a separate isolate, so a large report
/// cannot block the UI.
Future<ReportSummary> readReportSummary(String reportJsonPath) =>
    Isolate.run(() => _readSync(reportJsonPath));

ReportSummary _readSync(String path) =>
    ReportSummary.fromJson(jsonDecode(File(path).readAsStringSync()));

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
