import '../l10n/app_localizations.dart';
import '../scan/scan_failure.dart';

/// A button a failure screen can offer. The screen wires each to the
/// controller.
enum RecoveryAction { retry, resetToDefaults }

typedef LocalizedText = String Function(AppLocalizations l10n);

/// What a failure screen says and offers: what happened, what to do next, and
/// the buttons that do it.
class FailureResponse {
  const FailureResponse({
    required this.message,
    required this.nextStep,
    this.actions = const [],
  });

  final LocalizedText message;
  final LocalizedText nextStep;
  final List<RecoveryAction> actions;
}

/// The one place a [ScanFailureKind] gets its text (both languages) and next action.
/// A new kind does not compile until it has a row here.
FailureResponse failureResponse(ScanFailureKind kind) => switch (kind) {
  ScanFailureKind.scannerMissing => FailureResponse(
    message: (l) => l.failureScannerMissing,
    nextStep: (l) => l.failureScannerMissingNext,
  ),
  ScanFailureKind.scanFailed => FailureResponse(
    message: (l) => l.failureScanFailed,
    nextStep: (l) => l.failureScanFailedNext,
    actions: [RecoveryAction.retry],
  ),
  ScanFailureKind.usageRejected => FailureResponse(
    message: (l) => l.failureUsageRejected,
    nextStep: (l) => l.failureUsageRejectedNext,
    actions: [RecoveryAction.resetToDefaults],
  ),
  ScanFailureKind.unexpectedExit => FailureResponse(
    message: (l) => l.failureUnexpectedExit,
    nextStep: (l) => l.failureUnexpectedExitNext,
    actions: [RecoveryAction.retry],
  ),
  ScanFailureKind.reportMissing => FailureResponse(
    message: (l) => l.failureReportMissing,
    nextStep: (l) => l.failureReportMissingNext,
    actions: [RecoveryAction.retry],
  ),
  ScanFailureKind.reportUnreadable => FailureResponse(
    message: (l) => l.failureReportUnreadable,
    nextStep: (l) => l.failureReportUnreadableNext,
    actions: [RecoveryAction.retry],
  ),
  ScanFailureKind.reportIncompatible => FailureResponse(
    message: (l) => l.failureReportIncompatible,
    nextStep: (l) => l.failureReportIncompatibleNext,
  ),
  ScanFailureKind.privacyMismatch => FailureResponse(
    message: (l) => l.failurePrivacyMismatch,
    nextStep: (l) => l.failurePrivacyMismatchNext,
    actions: [RecoveryAction.retry],
  ),
};
