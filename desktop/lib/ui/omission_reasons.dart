import '../l10n/app_localizations.dart';

/// Which report map a reason key comes from: `coverage.skipped` or
/// `coverage.failed`.
enum OmissionKind { skipped, failed }

class ReasonText {
  const ReasonText(this.label, this.explanation);

  final String label;
  final String explanation;
}

typedef _Reason = ReasonText Function(AppLocalizations l10n);

/// The one place a report reason key gets its text, in both languages. Keys are the
/// `snake_case` values of `SkipReason` and `FailureKind` in
/// `src/engine/vocab.rs`; a test compares them with the report schema.
final Map<(OmissionKind, String), _Reason> _reasons = {
  (OmissionKind.skipped, 'binary'): (l) =>
      ReasonText(l.skipBinaryLabel, l.skipBinaryExplanation),
  (OmissionKind.skipped, 'oversized'): (l) =>
      ReasonText(l.skipOversizedLabel, l.skipOversizedExplanation),
  (OmissionKind.skipped, 'minified'): (l) =>
      ReasonText(l.skipMinifiedLabel, l.skipMinifiedExplanation),
  (OmissionKind.skipped, 'symlink'): (l) =>
      ReasonText(l.skipSymlinkLabel, l.skipSymlinkExplanation),
  (OmissionKind.skipped, 'special'): (l) =>
      ReasonText(l.skipSpecialLabel, l.skipSpecialExplanation),
  (OmissionKind.skipped, 'excluded'): (l) =>
      ReasonText(l.skipExcludedLabel, l.skipExcludedExplanation),
  (OmissionKind.skipped, 'gitignored'): (l) =>
      ReasonText(l.skipGitignoredLabel, l.skipGitignoredExplanation),
  (OmissionKind.skipped, 'nested_repository'): (l) => ReasonText(
    l.skipNestedRepositoryLabel,
    l.skipNestedRepositoryExplanation,
  ),
  (OmissionKind.failed, 'io'): (l) =>
      ReasonText(l.failIoLabel, l.failIoExplanation),
  (OmissionKind.failed, 'parse'): (l) =>
      ReasonText(l.failParseLabel, l.failParseExplanation),
  (OmissionKind.failed, 'internal'): (l) =>
      ReasonText(l.failInternalLabel, l.failInternalExplanation),
};

Set<(OmissionKind, String)> get knownReasons => _reasons.keys.toSet();

/// The label and explanation for [key], in the language of [l10n]. A key the table does not
/// know shows itself with a generic explanation, so a newer scanner's report
/// still displays.
ReasonText explainReason(
  AppLocalizations l10n,
  OmissionKind kind,
  String key,
) =>
    _reasons[(kind, key)]?.call(l10n) ??
    ReasonText(key, l10n.reasonUnknownExplanation);
