// Every screen in both languages, at the window the app opens at (800 x 600).
// English text is longer, so each screen is scrolled to its end and any layout
// overflow fails the test. In English no Japanese may be left on screen except
// the name of the language switch.
import 'dart:async';

import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_failure.dart';
import 'package:codecensus_desktop/scan/scan_progress.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:codecensus_desktop/ui/failure_responses.dart';
import 'package:codecensus_desktop/ui/result_view.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as p;

import 'details_support.dart';
import 'localized_support.dart';
import 'support.dart';

const reportPath = '/out/codecensus-report.json';

/// The outcome (and reader) that makes the controller end in [kind].
({ScanOutcome outcome, ReportReader? reader}) endingIn(ScanFailureKind kind) {
  const ok = ScanSucceeded(reportPath);
  Future<ReportSummary> throws(Object e) async => throw e;
  return switch (kind) {
    ScanFailureKind.scannerMissing => (
      outcome: const ScanFailed(null),
      reader: null,
    ),
    ScanFailureKind.scanFailed => (outcome: const ScanFailed(1), reader: null),
    ScanFailureKind.usageRejected => (
      outcome: const ScanFailed(2),
      reader: null,
    ),
    ScanFailureKind.unexpectedExit => (
      outcome: const ScanFailed(-9),
      reader: null,
    ),
    ScanFailureKind.reportMissing => (
      outcome: ok,
      reader: (_) => throws(const ReportProblem(ScanFailureKind.reportMissing)),
    ),
    ScanFailureKind.reportUnreadable => (
      outcome: ok,
      reader: (_) => throws(const FormatException('bad')),
    ),
    ScanFailureKind.reportIncompatible => (
      outcome: ok,
      reader: (_) =>
          throws(const ReportProblem(ScanFailureKind.reportIncompatible)),
    ),
    ScanFailureKind.privacyMismatch => (
      outcome: ok,
      reader: (_) async => ReportSummary.fromJson(
        loadReport('mixed-small')
          ..['meta'] = {
            ...(loadReport('mixed-small')['meta']! as Map<String, Object?>),
            'privacy': 'plain',
          },
      ),
    ),
  };
}

void main() {
  for (final language in AppLanguage.values) {
    final l10n = textsOf(language);

    group(language.name, () {
      testWidgets('idle screen', (tester) async {
        useDefaultWindow(tester);
        await pumpApp(
          tester,
          fakeController(),
          unsavedLanguage(language),
          picked: '/data/project-a',
        );
        expect(find.text(l10n.appTitle), findsOneWidget);
        expect(find.text(l10n.localOnlyNotice), findsOneWidget);
        expect(find.text(l10n.folderHeading), findsOneWidget);
        expect(find.text(l10n.dropHint), findsOneWidget);
        expect(find.text(l10n.chooseFolder), findsOneWidget);
        expect(find.text(l10n.noFolderSelected), findsOneWidget);
        expect(find.text(l10n.startScan), findsOneWidget);
        expect(find.text('日本語'), findsOneWidget);
        expect(find.text('English'), findsOneWidget);
        final seen = await scrollThrough(tester, language);
        expect(seen, contains(l10n.privacyHeading));
        expect(seen, contains(l10n.privacyContents));
        expect(seen, contains(l10n.privacyHashedLead));
        expect(
          seen,
          contains(
            '${l10n.privacyExampleOriginal}: ${l10n.privacyExamplePath}',
          ),
        );
        expect(seen, contains(l10n.outputHeading));
        expect(seen, contains(l10n.outputRemains));
      });

      for (final platform in [TargetPlatform.macOS, TargetPlatform.windows]) {
        testWidgets('${platform.name}: what the system panel keeps', (
          tester,
        ) async {
          useDefaultWindow(tester);
          debugDefaultTargetPlatformOverride = platform;
          try {
            await pumpApp(
              tester,
              fakeController(),
              unsavedLanguage(language),
              picked: '/data/project-a',
            );
            final seen = await scrollThrough(tester, language);
            expect(
              seen,
              contains(
                platform == TargetPlatform.macOS
                    ? l10n.osMemoryMac
                    : l10n.osMemoryWindows,
              ),
            );
          } finally {
            debugDefaultTargetPlatformOverride = null;
          }
        });
      }

      testWidgets('folder chosen, with a long path', (tester) async {
        useDefaultWindow(tester);
        const path =
            '/Users/someone/Documents/clients/very-long-customer-name/'
            'projects/2026/legacy-system-migration/source-code-checkout';
        await pumpApp(
          tester,
          fakeController(),
          unsavedLanguage(language),
          picked: path,
        );
        await tester.tap(find.text(l10n.chooseFolder));
        await tester.pump();
        expect(find.text('${l10n.selectedFolder}: $path'), findsOneWidget);
        expect(find.text(l10n.changeFolderHint), findsOneWidget);
        await scrollThrough(tester, language);
      });

      testWidgets('scanning with a large count, then cancelling', (
        tester,
      ) async {
        useDefaultWindow(tester);
        final done = Completer<ScanOutcome>();
        late ScanControl control;
        await pumpApp(
          tester,
          fakeController(
            runScan: (_, c) {
              control = c;
              return done.future;
            },
          ),
          unsavedLanguage(language),
          picked: '/data/project-a',
        );
        await chooseAndStart(tester, language, settle: false);
        control.reportProgress(const ProgressCounted(1234567, 9999999));
        await tester.pump();
        expect(find.text(l10n.scanning), findsOneWidget);
        expect(find.text(l10n.scanProgress(1234567, 9999999)), findsOneWidget);
        expect(find.text(l10n.cancelScan), findsOneWidget);
        await scrollThrough(tester, language);

        await tester.tap(find.text(l10n.cancelScan));
        await tester.pump();
        expect(find.text(l10n.cancelling), findsOneWidget);
        expectNoJapanese(tester, language);

        done.complete(const ScanCancelled());
        await tester.pumpAndSettle();
        expect(find.text(l10n.scanCancelled), findsOneWidget);
        await scrollThrough(tester, language);
      });

      for (final problem in PreflightProblem.values) {
        testWidgets('refused: ${problem.name}', (tester) async {
          useDefaultWindow(tester);
          await pumpApp(
            tester,
            fakeController(preflight: (_, _) async => problem),
            unsavedLanguage(language),
            picked: '/data/project-a',
          );
          await chooseAndStart(tester, language);
          final message = switch (problem) {
            PreflightProblem.inputMissing => l10n.problemInputMissing,
            PreflightProblem.inputNotFolder => l10n.problemInputNotFolder,
            PreflightProblem.inputUnreadable => l10n.problemInputUnreadable,
            PreflightProblem.outputInsideInput => l10n.problemOutputInsideInput,
            PreflightProblem.outputNotWritable => l10n.problemOutputNotWritable,
          };
          expect(find.text(message), findsOneWidget);
          expect(
            find.descendant(
              of: find.byKey(const ValueKey('problem-recovery')),
              matching: find.text(
                problem.fixesInput ? l10n.chooseFolder : l10n.changeOutput,
              ),
            ),
            findsOneWidget,
          );
          await scrollThrough(tester, language);
        });
      }

      for (final kind in ScanFailureKind.values) {
        testWidgets('failed: ${kind.name}', (tester) async {
          useDefaultWindow(tester);
          final ending = endingIn(kind);
          await pumpApp(
            tester,
            fakeController(
              runScan: (_, _) async => ending.outcome,
              readReport: ending.reader,
            ),
            unsavedLanguage(language),
            picked: '/data/project-a',
          );
          await chooseAndStart(tester, language);
          final response = failureResponse(kind);
          expect(find.text(response.message(l10n)), findsOneWidget);
          expect(
            find.text(
              '${l10n.failureNextStepLabel}: ${response.nextStep(l10n)}',
            ),
            findsOneWidget,
          );
          for (final action in response.actions) {
            expect(
              find.text(switch (action) {
                RecoveryAction.retry => l10n.retryScan,
                RecoveryAction.resetToDefaults => l10n.resetSettings,
              }),
              findsOneWidget,
            );
          }
          await scrollThrough(tester, language);
        });
      }

      testWidgets('failed: the raw scanner output', (tester) async {
        useDefaultWindow(tester);
        await pumpApp(
          tester,
          fakeController(
            runScan: (_, _) async => const ScanFailed(1, [
              'scanning 1 root(s)',
              'error: scan path does not exist: /x',
            ]),
          ),
          unsavedLanguage(language),
          picked: '/data/project-a',
        );
        await chooseAndStart(tester, language);
        await tester.tap(find.text(l10n.failureDetails));
        await tester.pump();
        expect(find.text(l10n.failureDetailsNote), findsOneWidget);
        final seen = await scrollThrough(tester, language);
        expect(seen.any((t) => t.startsWith(l10n.failureExitCode(1))), isTrue);
      });

      for (final (name, partial) in [
        ('mixed-small', false),
        ('js-app', false),
        ('omissions', false),
        ('omissions', true),
      ]) {
        testWidgets('result: $name${partial ? ', partial' : ''}', (
          tester,
        ) async {
          useDefaultWindow(tester);
          await pumpApp(
            tester,
            fakeController(
              runScan: (_, _) async =>
                  ScanSucceeded(reportPath, partial: partial),
              readReport: (_) async => loadSummary(name),
            ),
            unsavedLanguage(language),
            picked: '/data/project-a',
          );
          await chooseAndStart(tester, language);
          final seen = await scrollThrough(tester, language);
          expect(seen, contains(l10n.scanResult));
          expect(seen, contains(l10n.viewSummary));
          expect(seen, contains(l10n.viewDetails));
          expect(seen, contains(l10n.languagesSectionTitle));
          expect(seen, contains(l10n.sharingNotice));
          if (partial) expect(seen, contains(l10n.partialTitle));
          if (name == 'omissions') {
            expect(seen, contains(l10n.omissionsSectionTitle));
          }
        });
      }

      for (final name in [
        'maven-springboot-hashed',
        'maven-springboot-aggregate',
        'maven-springboot-plain',
        'secrets-planted-hashed',
        'touchpoints-java-hashed',
      ]) {
        testWidgets('details: $name', (tester) async {
          useDefaultWindow(tester);
          final outDir = outDirWith(detailsReportBytes(name));
          await pumpApp(
            tester,
            fakeController(
              runScan: (_, _) async =>
                  ScanSucceeded(p.join(outDir.path, reportJsonFileName)),
              // The scan asks for `hashed`, so the summary must be a hashed
              // report; the details read the file of the level under test.
              readReport: (_) async => ReportSummary.fromJson(
                detailsReportRaw('maven-springboot-hashed'),
              ),
              runDir: outDir,
            ),
            unsavedLanguage(language),
            picked: '/data/project-a',
          );
          await chooseAndStart(tester, language);
          final toggle = find.descendant(
            of: find.byType(ResultView),
            matching: find.text(l10n.viewDetails),
          );
          await tester.scrollUntilVisible(
            toggle,
            300,
            scrollable: find.byType(Scrollable).first,
          );
          await tester.tap(toggle);
          await tester.pump();
          await pumpUntil(tester, find.text(l10n.metaTitle));
          final seen = await scrollThrough(tester, language);
          expect(seen, contains(l10n.detailsTitle));
          expect(seen, contains(l10n.limitsTitle));
        });
      }

      testWidgets('missing scanner', (tester) async {
        useDefaultWindow(tester);
        await pumpApp(
          tester,
          fakeController(),
          unsavedLanguage(language),
          scannerUsable: false,
        );
        expect(find.text(l10n.scannerUnavailableTitle), findsOneWidget);
        expect(find.text(l10n.scannerUnavailableBody), findsOneWidget);
        expect(find.text('日本語'), findsOneWidget);
        expect(find.text('English'), findsOneWidget);
        expect(tester.takeException(), isNull);
        expectNoJapanese(tester, language);
      });
    });
  }
}
