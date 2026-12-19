import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';

import 'json_fields.dart';
import 'json_sections.dart';
import 'scan_request.dart';

/// A table row the details view can search. [searchText] is every value the
/// row shows, lower-cased and joined, so a search matches what the reviewer
/// sees. It is built on demand: only the worker that filters needs it.
abstract interface class DetailsRow {
  String get searchText;
}

String _search(Iterable<Object?> values) =>
    values.whereType<Object>().join('\n').toLowerCase();

/// `meta`: which tool ran, when, and how. The options never hold paths.
class DetailsMeta {
  const DetailsMeta({
    required this.collectorVersion,
    required this.schemaVersion,
    required this.generatedAt,
    required this.hostOsFamily,
    required this.durationMs,
    required this.privacy,
    required this.rootCount,
    required this.maxFileSizeBytes,
  });

  factory DetailsMeta.fromJson(Object? json) {
    final meta = jsonObject(json, 'meta');
    final options = jsonObject(meta['options'], 'meta.options');
    return DetailsMeta(
      collectorVersion: jsonString(meta, 'collector_version'),
      schemaVersion: jsonString(meta, 'schema_version'),
      generatedAt: jsonString(meta, 'generated_at'),
      hostOsFamily: jsonString(meta, 'host_os_family'),
      durationMs: jsonInt(meta, 'duration_ms'),
      privacy: Privacy.fromCliValue(jsonString(meta, 'privacy')),
      rootCount: jsonInt(options, 'root_count'),
      maxFileSizeBytes: jsonInt(options, 'max_file_size_bytes'),
    );
  }

  final String collectorVersion;
  final String schemaVersion;

  /// RFC 3339 in UTC, as the report writes it.
  final String generatedAt;
  final String hostOsFamily;
  final int durationMs;
  final Privacy privacy;
  final int rootCount;
  final int maxFileSizeBytes;
}

/// One entry of `coverage.files`. [id] is a hash under `hashed` and a path
/// relative to the scan root under `plain`. [reason] is the `skipped` reason
/// or `failed` error key, and null for a file that was read.
class CoverageRow implements DetailsRow {
  CoverageRow({
    required this.id,
    required this.status,
    required this.reason,
    required this.syntaxErrors,
  });

  factory CoverageRow.fromJson(Object? json) {
    final file = jsonObject(json, 'coverage.files[]');
    final status = jsonString(file, 'status');
    return CoverageRow(
      id: jsonString(file, 'id'),
      status: status,
      reason: switch (status) {
        'skipped' => jsonString(file, 'reason'),
        'failed' => jsonString(file, 'error'),
        _ => null,
      },
      syntaxErrors: file['syntax_errors'] == true,
    );
  }

  final String id;
  final String status;
  final String? reason;
  final bool syntaxErrors;

  @override
  String get searchText => _search([id, status, reason]);
}

/// `coverage`: the per-file records and the total they should add up to.
class CoverageDetails {
  const CoverageDetails({required this.filesTotal, required this.rows});

  factory CoverageDetails.fromJson(Object? json) {
    final coverage = jsonObject(json, 'coverage');
    return CoverageDetails(
      filesTotal: jsonInt(coverage, 'files_total'),
      rows: [
        for (final file in jsonList(coverage['files'], 'coverage.files'))
          CoverageRow.fromJson(file),
      ],
    );
  }

  /// `coverage.files_total`, which counts every file the scanner could list,
  /// whether or not [rows] has a record for it.
  final int filesTotal;
  final List<CoverageRow> rows;
}

/// `DeclaredVersion`: how a version was stated and what could be read of it.
class DeclaredVersion {
  const DeclaredVersion({
    required this.status,
    this.value,
    this.min,
    this.max,
    this.maxInclusive = false,
  });

  factory DeclaredVersion.fromJson(Object? json) {
    final version = jsonObject(json, 'version');
    return DeclaredVersion(
      status: jsonString(version, 'status'),
      value: jsonStringOrNull(version, 'value'),
      min: jsonStringOrNull(version, 'min'),
      max: jsonStringOrNull(version, 'max'),
      maxInclusive: version['max_inclusive'] == true,
    );
  }

  /// `literal`, `from_property`, `managed`, `range` and the like. Kept as the
  /// report's string: a newer scanner may add one.
  final String status;
  final String? value;
  final String? min;
  final String? max;
  final bool maxInclusive;
}

/// One entry of `dependencies.dependencies`.
///
/// [name] is the coordinate in clear (`group:artifact`), present for a public
/// coordinate and for every coordinate under `plain`. [id] is the salted
/// identifier of one that is not named. Both are null under `aggregate` for
/// a coordinate that is not public. [manifest] is the declaring manifest,
/// null under `aggregate`.
class DependencyRow implements DetailsRow {
  DependencyRow({
    required this.name,
    required this.id,
    required this.visibility,
    required this.system,
    required this.buildSystem,
    required this.role,
    required this.scope,
    required this.version,
    required this.manifest,
  });

  factory DependencyRow.fromJson(Object? json) {
    final dep = jsonObject(json, 'dependencies[]');
    final coordinate = jsonObject(dep['coordinate'], 'coordinate');
    final namespace = jsonStringOrNull(coordinate, 'namespace');
    final name = jsonStringOrNull(coordinate, 'name');
    return DependencyRow(
      name: name == null
          ? null
          : (namespace == null ? name : '$namespace:$name'),
      id: jsonStringOrNull(coordinate, 'id'),
      visibility: jsonString(coordinate, 'visibility'),
      system: jsonString(coordinate, 'system'),
      buildSystem: jsonString(dep, 'build_system'),
      role: jsonString(dep, 'role'),
      scope: jsonString(dep, 'scope'),
      version: DeclaredVersion.fromJson(dep['version']),
      manifest: jsonStringOrNull(dep, 'manifest'),
    );
  }

  final String? name;
  final String? id;
  final String visibility;
  final String system;
  final String buildSystem;
  final String role;
  final String scope;
  final DeclaredVersion version;
  final String? manifest;

  /// What the table shows, and no more: the library (the name, or the
  /// identifier when there is no name), the role, scope, version and how it
  /// was written, the build system and the manifest. `visibility` and
  /// `system` are in the report but not in the table, so a search for them
  /// finds nothing.
  @override
  String get searchText => _search([
    name ?? id,
    role,
    scope,
    version.value,
    version.min,
    version.max,
    version.status,
    buildSystem,
    manifest,
  ]);
}

/// `dependencies`: the declarations the report lists, and how many of every
/// kind of visibility it counted, listed or not.
class DependencyDetails {
  const DependencyDetails({required this.rows, required this.byVisibility});

  factory DependencyDetails.fromJson(Object? json) {
    final deps = jsonObject(json, 'dependencies');
    final summary = jsonObject(deps['summary'], 'dependencies.summary');
    return DependencyDetails(
      rows: [
        for (final d in jsonList(deps['dependencies'], 'dependencies'))
          DependencyRow.fromJson(d),
      ],
      byVisibility: jsonCounts(
        summary['by_visibility'],
        'dependencies.summary.by_visibility',
      ),
    );
  }

  final List<DependencyRow> rows;

  /// `summary.by_visibility`: declarations of every role, by `public`,
  /// `declared_in_scan` or `not_public`.
  final Map<String, int> byVisibility;
}

/// One entry of `runtimes.targets`.
class RuntimeRow implements DetailsRow {
  RuntimeRow({
    required this.platform,
    required this.kind,
    required this.version,
    required this.manifest,
  });

  factory RuntimeRow.fromJson(Object? json) {
    final target = jsonObject(json, 'runtimes.targets[]');
    return RuntimeRow(
      platform: jsonString(target, 'platform'),
      kind: jsonString(target, 'kind'),
      version: jsonString(target, 'version'),
      manifest: jsonStringOrNull(target, 'manifest'),
    );
  }

  final String platform;
  final String kind;
  final String version;
  final String? manifest;

  @override
  String get searchText => _search([platform, kind, version, manifest]);
}

/// One thing the code or configuration reaches out to: a `Tally` from
/// `touchpoints`, or a configuration key and how often it is set.
/// [files] is null for a configuration key, which counts settings, not files.
class TouchpointRow implements DetailsRow {
  TouchpointRow({
    required this.category,
    required this.name,
    required this.files,
    required this.count,
  });

  final String category;
  final String name;
  final int? files;

  /// `evidence` of a `Tally`, or the number of times a configuration key is
  /// set.
  final int count;

  @override
  String get searchText => _search([category, name]);
}

/// `touchpoints`, one row per entry the scanner found. Entries with no file
/// and no evidence are left out: they say nothing was found.
List<TouchpointRow> _touchpointRows(Object? json) {
  final touchpoints = jsonObject(json, 'touchpoints');
  final rows = <TouchpointRow>[];
  void tally(String category, String name, Object? value) {
    final t = jsonObject(value, 'touchpoints.$category.$name');
    final files = jsonInt(t, 'files');
    final evidence = jsonInt(t, 'evidence');
    if (files == 0 && evidence == 0) return;
    rows.add(
      TouchpointRow(
        category: category,
        name: name,
        files: files,
        count: evidence,
      ),
    );
  }

  for (final MapEntry(key: category, value: section) in touchpoints.entries) {
    if (category == 'config_keys') {
      for (final MapEntry(:key, :value) in jsonCounts(
        section,
        category,
      ).entries) {
        if (value > 0) {
          rows.add(
            TouchpointRow(
              category: category,
              name: key,
              files: null,
              count: value,
            ),
          );
        }
      }
    } else if (category == 'file_io') {
      tally(category, category, section);
    } else {
      for (final MapEntry(:key, :value) in jsonObject(
        section,
        category,
      ).entries) {
        tally(category, key, value);
      }
    }
  }
  return rows;
}

/// One kind of likely secret, as a count. The report holds no value, no part
/// of one and no location, and this class has no field that could hold one.
class SecretKindCount {
  const SecretKindCount(this.kind, this.files, this.occurrences);

  final String kind;
  final int files;
  final int occurrences;
}

/// `secrets`: counts only. Parsing reads the four count fields and nothing
/// else, so no other key of the section can reach the screen.
class SecretCounts {
  const SecretCounts({
    required this.filesScanned,
    required this.filesWithSecrets,
    required this.total,
    required this.kinds,
  });

  factory SecretCounts.fromJson(Object? json) {
    final secrets = jsonObject(json, 'secrets');
    final kinds = jsonObject(secrets['kinds'], 'secrets.kinds');
    return SecretCounts(
      filesScanned: jsonInt(secrets, 'files_scanned'),
      filesWithSecrets: jsonInt(secrets, 'files_with_secrets'),
      total: jsonInt(secrets, 'total'),
      kinds: [
        for (final MapEntry(:key, :value) in kinds.entries)
          SecretKindCount(
            key,
            jsonInt(jsonObject(value, 'secrets.kinds.$key'), 'files'),
            jsonInt(jsonObject(value, 'secrets.kinds.$key'), 'occurrences'),
          ),
      ],
    );
  }

  final int filesScanned;
  final int filesWithSecrets;
  final int total;
  final List<SecretKindCount> kinds;
}

/// What the details view shows of `codecensus-report.json`, as typed rows.
/// Unknown sections and fields are ignored; a missing or mistyped one throws
/// [FormatException]. The values are exactly the report's: nothing is
/// derived, scored or rated.
class ReportDetails {
  const ReportDetails({
    required this.meta,
    required this.coverage,
    required this.dependencies,
    required this.runtimes,
    required this.touchpoints,
    required this.secrets,
  });

  /// Reads only the sections the view shows, so the `graph`, `metrics`,
  /// `tokens` and `inventory` sections that make up most of a large report are
  /// never decoded.
  factory ReportDetails.parse(Uint8List reportJson) {
    final sections = JsonSections.scan(reportJson);
    Object? section(String key) =>
        sections.decode(key) ?? (throw FormatException('missing section $key'));
    final runtimes = jsonObject(section('runtimes'), 'runtimes');
    return ReportDetails(
      meta: DetailsMeta.fromJson(section('meta')),
      coverage: CoverageDetails.fromJson(section('coverage')),
      dependencies: DependencyDetails.fromJson(section('dependencies')),
      runtimes: [
        for (final t in jsonList(runtimes['targets'], 'runtimes.targets'))
          RuntimeRow.fromJson(t),
      ],
      touchpoints: _touchpointRows(section('touchpoints')),
      secrets: SecretCounts.fromJson(section('secrets')),
    );
  }

  final DetailsMeta meta;
  final CoverageDetails coverage;
  final DependencyDetails dependencies;
  final List<RuntimeRow> runtimes;
  final List<TouchpointRow> touchpoints;
  final SecretCounts secrets;
}

/// Reads and parses the report in a separate isolate and returns the result
/// without copying it. Used by tests and tools; the view uses
/// `DetailsWorker`, which also filters off the UI isolate.
Future<ReportDetails> readReportDetails(String reportJsonPath) => Isolate.run(
  () => ReportDetails.parse(File(reportJsonPath).readAsBytesSync()),
);
