// Every stage of the one screen in both languages, at the window the app
// opens at (800 x 600). Each stage must fit that window without scrolling
// and, in English, show no Japanese except the name of the language switch.
// The dialogs (info, details, plain confirmation) are scrolled to their end.
import 'dart:async';

import 'package:codecensus_desktop/app_language.dart';
import 'package:codecensus_desktop/l10n/app_localizations.dart';
import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_failure.dart';
import 'package:codecensus_desktop/scan/scan_progress.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:codecensus_desktop/ui/failure_responses.dart';
import 'package:codecensus_desktop/ui/privacy_choice.dart';
import 'package:codecensus_desktop/ui/privacy_text.dart';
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

/// The notes the about-names dialog holds at [level].
List<String> aboutNamesNotes(AppLocalizations l10n, Privacy level) => [
  l10n.privacyContents,
  ...switch (level) {
    Privacy.hashed => [
      l10n.privacyHashedLead,
      l10n.privacyHashedLinkable,
      l10n.privacyHashedClear,
    ],
    Privacy.aggregate => [
      l10n.privacyAggregateLead,
      l10n.privacyAggregateClear,
    ],
    Privacy.plain => [l10n.privacyPlainLead, l10n.privacyPlainAuthors],
  },
  l10n.privacyNotSaved,
];

/// The `meta.privacy` of the details reports, by level.
String reportFor(Privacy level) => 'maven-springboot-${level.cliValue}';

void main() {
  for (final language in AppLanguage.values) {
    final l10n = textsOf(language);

    group(language.name, () {
      testWidgets('setup, no folder', (tester) async {
        useDefaultWindow(tester);
        await pumpApp(
          tester,
          fakeController(),
          unsavedLanguage(language),
          picked: '/data/project-a',
        );
        expect(find.text(l10n.appTitle), findsOneWidget);
        expect(find.text(l10n.localOnlyNotice), findsOneWidget);
        expect(find.text(l10n.dropTitle), findsOneWidget);
        expect(find.text(l10n.dropOr), findsOneWidget);
        expect(find.text(l10n.chooseFolder), findsOneWidget);
        expect(find.text(l10n.namesLabel), findsOneWidget);
        for (final level in Privacy.values) {
          expect(find.text(levelName(l10n, level)), findsOneWidget);
        }
        expect(find.textContaining(l10n.levelHashedHint), findsOneWidget);
        expect(find.text(l10n.outputLocation), findsOneWidget);
        expect(find.byKey(const ValueKey('output-root')), findsOneWidget);
        expect(find.text(l10n.changeShort), findsOneWidget);
        expect(find.text(l10n.startScan), findsOneWidget);
        expect(
          tester
              .widget<FilledButton>(
                find.ancestor(
                  of: find.text(l10n.startScan),
                  matching: find.byType(FilledButton),
                ),
              )
              .onPressed,
          isNull,
          reason: 'no folder, nothing to start',
        );
        expect(find.text('日本語'), findsOneWidget);
        expect(find.text('English'), findsOneWidget);
        await scrollThrough(tester, language);
      });

      testWidgets('about the names: every level, and what is not saved', (
        tester,
      ) async {
        useDefaultWindow(tester);
        await pumpApp(
          tester,
          fakeController(),
          unsavedLanguage(language),
          picked: '/data/project-a',
        );
        for (final level in Privacy.values) {
          await pickLevel(tester, level);
          final dialog = await openInfo(tester, 'about-names');
          expect(
            find.descendant(of: dialog, matching: find.text(l10n.aboutNames)),
            findsOneWidget,
          );
          final seen = await scrollThrough(tester, language, within: dialog);
          expect(seen, containsAll(aboutNamesNotes(l10n, level)));
          await closeInfo(tester, l10n);
        }
      });

      testWidgets('about the save location', (tester) async {
        useDefaultWindow(tester);
        await pumpApp(
          tester,
          fakeController(),
          unsavedLanguage(language),
          picked: '/data/project-a',
        );
        final dialog = await openInfo(tester, 'about-output');
        final seen = await scrollThrough(tester, language, within: dialog);
        expect(seen, contains(l10n.outputNewFolder));
        expect(seen, contains(l10n.outputRemains));
        expect(seen, isNot(contains(l10n.osMemoryMac)));
        expect(seen, isNot(contains(l10n.osMemoryWindows)));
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
            final dialog = await openInfo(tester, 'about-output');
            final seen = await scrollThrough(tester, language, within: dialog);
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
        final semantics = tester.ensureSemantics();
        await pumpApp(
          tester,
          fakeController(),
          unsavedLanguage(language),
          picked: path,
        );
        await tester.tap(find.text(l10n.chooseFolder));
        await tester.pump();
        expect(
          tester
              .widget<Text>(find.byKey(const ValueKey('selected-folder')))
              .data,
          path,
        );
        expect(
          find.bySemanticsLabel('${l10n.selectedFolder}: $path'),
          findsOneWidget,
        );
        expect(
          find.descendant(
            of: find.byKey(const ValueKey('drop-zone')),
            matching: find.text(l10n.changeFolder),
          ),
          findsOneWidget,
        );
        expect(find.text(l10n.chooseFolder), findsNothing);
        await scrollThrough(tester, language);
        semantics.dispose();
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
        expect(find.text(l10n.startScan), findsOneWidget);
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
          expect(find.byKey(const ValueKey('failure-view')), findsOneWidget);
          final response = failureResponse(kind);
          expect(find.text(response.message(l10n)), findsOneWidget);
          expect(find.text(response.nextStep(l10n)), findsOneWidget);
          for (final action in response.actions) {
            expect(
              find.text(switch (action) {
                RecoveryAction.retry => l10n.retryScan,
                RecoveryAction.resetToDefaults => l10n.resetSettings,
              }),
              findsOneWidget,
            );
          }
          expect(
            find.descendant(
              of: find.byKey(const ValueKey('failure-back')),
              matching: find.text(l10n.backToSetup),
            ),
            findsOneWidget,
          );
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
        await tester.pumpAndSettle();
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
          expect(find.byKey(const ValueKey('done-view')), findsOneWidget);
          for (final text in [
            l10n.doneTitle,
            l10n.newScan,
            l10n.statFiles,
            l10n.statLines,
            l10n.statLanguages,
            l10n.openReport,
            l10n.openFolder,
            l10n.showDetails,
          ]) {
            expect(find.text(text), findsOneWidget, reason: text);
          }
          expect(find.byKey(const ValueKey('language-bars')), findsOneWidget);
          expect(
            find.byKey(const ValueKey('partial-short')),
            partial ? findsOneWidget : findsNothing,
          );
          if (partial) expect(find.text(l10n.partialShort), findsOneWidget);
          await scrollThrough(tester, language);

          final dialog = await openDetails(tester);
          final seen = await scrollThrough(tester, language, within: dialog);
          expect(seen, contains(l10n.viewSummary));
          expect(seen, contains(l10n.viewDetails));
          expect(seen, contains(l10n.languagesSectionTitle));
          expect(seen, contains(l10n.sharingNotice));
          if (partial) expect(seen, contains(l10n.partialTitle));
          if (name == 'omissions') {
            expect(seen, contains(l10n.omissionsSectionTitle));
          }
          await tester.tap(find.byKey(const ValueKey('close-details')));
          await tester.pumpAndSettle();
          expect(dialog, findsNothing);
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
          final dialog = await openDetails(tester);
          await showDetailsView(tester, dialog, l10n);
          final seen = await scrollThrough(tester, language, within: dialog);
          expect(seen, contains(l10n.detailsTitle));
          expect(seen, contains(l10n.limitsTitle));
        });
      }

      for (final level in Privacy.values) {
        testWidgets('names: ${level.cliValue}', (tester) async {
          useDefaultWindow(tester);
          await pumpApp(
            tester,
            fakeController(),
            unsavedLanguage(language),
            picked: '/data/project-a',
          );
          await pickLevel(tester, level);
          expect(selectedLevel(tester), level);
          final current = find.byKey(const ValueKey('privacy-current'));
          final shown = textsIn(tester, current).single;
          switch (level) {
            case Privacy.hashed:
              expect(shown, contains(l10n.levelHashedHint));
              expect(shown, contains(l10n.privacyExamplePath));
              expect(shown, contains(privacyExampleHashed));
            case Privacy.aggregate:
              expect(shown, contains(l10n.levelAggregateHint));
              expect(shown, isNot(contains(l10n.privacyExamplePath)));
            case Privacy.plain:
              expect(shown, contains(l10n.levelPlainHint));
              expect(shown, contains(l10n.privacyExamplePath));
              expect(shown, isNot(contains(privacyExampleHashed)));
          }
          await scrollThrough(tester, language);
        });
      }

      testWidgets('plain confirmation: shown, then cancelled', (tester) async {
        useDefaultWindow(tester);
        var scans = 0;
        await pumpApp(
          tester,
          fakeController(
            runScan: (_, _) async {
              scans++;
              return const ScanFailed(1);
            },
          ),
          unsavedLanguage(language),
          picked: '/data/project-a',
        );
        await tester.tap(find.text(l10n.chooseFolder));
        await tester.pump();
        await pickLevel(tester, Privacy.plain);
        await pressStart(tester, l10n);
        final dialog = find.byKey(const ValueKey('plain-confirmation'));
        expect(dialog, findsOneWidget);
        for (final text in [
          l10n.plainConfirmTitle,
          l10n.plainConfirmBody,
          l10n.plainConfirmAsk,
          l10n.plainConfirmCancel,
          l10n.plainConfirmOk,
        ]) {
          expect(
            find.descendant(of: dialog, matching: find.text(text)),
            findsOneWidget,
          );
        }
        expect(tester.takeException(), isNull);
        expectNoJapanese(tester, language);

        await tester.tap(find.text(l10n.plainConfirmCancel));
        await tester.pumpAndSettle();
        expect(dialog, findsNothing);
        expect(scans, 0);
        expect(selectedLevel(tester), Privacy.hashed);
        expect(find.textContaining(l10n.levelHashedHint), findsOneWidget);
        await scrollThrough(tester, language);
      });

      for (final level in Privacy.values) {
        testWidgets('banner and next scan setting: ${level.cliValue}', (
          tester,
        ) async {
          useDefaultWindow(tester);
          await pumpApp(
            tester,
            fakeController(
              runScan: (_, _) async => const ScanSucceeded(reportPath),
              readReport: (_) async =>
                  ReportSummary.fromJson(detailsReportRaw(reportFor(level))),
            ),
            unsavedLanguage(language),
            picked: '/data/project-a',
          );
          await tester.tap(find.text(l10n.chooseFolder));
          await tester.pump();
          await pickLevel(tester, level);
          await pressStart(tester, l10n);
          if (level == Privacy.plain) {
            await tester.tap(find.text(l10n.plainConfirmOk));
            await tester.pumpAndSettle();
          }
          final dialog = await openDetails(tester);
          final banner = find.descendant(
            of: dialog,
            matching: find.byKey(const ValueKey('result-privacy-banner')),
          );
          expect(banner, findsOneWidget);
          expect(
            find.descendant(
              of: banner,
              matching: find.text('${l10n.privacyLevel}: ${level.cliValue}'),
            ),
            findsOneWidget,
          );
          expect(
            find.descendant(
              of: banner,
              matching: find.text(privacyDescription(l10n, level)),
            ),
            findsOneWidget,
          );
          await scrollThrough(tester, language, within: dialog);
          await tester.tap(find.byKey(const ValueKey('close-details')));
          await tester.pumpAndSettle();

          // The level comes back to hashed when a scan starts, so a new scan
          // starts from the setting of the next scan, not the one that ran.
          await tester.tap(find.byKey(const ValueKey('new-scan')));
          await tester.pumpAndSettle();
          expect(selectedLevel(tester), Privacy.hashed);
          expect(find.textContaining(l10n.levelHashedHint), findsOneWidget);
          await scrollThrough(tester, language);
        });
      }

      testWidgets('banner is repeated in the details view', (tester) async {
        useDefaultWindow(tester);
        final outDir = outDirWith(detailsReportBytes(reportFor(Privacy.plain)));
        await pumpApp(
          tester,
          fakeController(
            runScan: (_, _) async =>
                ScanSucceeded(p.join(outDir.path, reportJsonFileName)),
            readReport: (_) async => ReportSummary.fromJson(
              detailsReportRaw(reportFor(Privacy.hashed)),
            ),
            runDir: outDir,
          ),
          unsavedLanguage(language),
          picked: '/data/project-a',
        );
        await chooseAndStart(tester, language);
        final dialog = await openDetails(tester);
        await showDetailsView(tester, dialog, l10n);
        final seen = await scrollThrough(tester, language, within: dialog);
        expect(seen, contains(privacyDescription(l10n, Privacy.plain)));
        expect(seen, contains(privacyDescription(l10n, Privacy.hashed)));
      });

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
