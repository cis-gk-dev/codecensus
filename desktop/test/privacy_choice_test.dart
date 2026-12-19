import 'dart:async';
import 'dart:io';

import 'package:codecensus_desktop/scan/preflight.dart';
import 'package:codecensus_desktop/scan/report_summary.dart';
import 'package:codecensus_desktop/scan/scan_controller.dart';
import 'package:codecensus_desktop/scan/scan_request.dart';
import 'package:codecensus_desktop/scan/scanner_process.dart';
import 'package:flutter_test/flutter_test.dart';

import 'details_support.dart';
import 'support.dart';

const confirmFlag = '--confirm-plain';

/// The privacy level is part of one scan's request: chosen per scan, back to
/// `hashed` as soon as a scan starts, and confirmed for `plain` one scan at a
/// time.
void main() {
  late List<ScanRequest> requests;
  var runFolders = 0;

  /// A controller whose fake scanner records each request and whose report
  /// always has the level that was asked for.
  ScanController make({ScanOutcome? outcome}) {
    requests = [];
    runFolders = 0;
    return ScanController(
      outputRoot: Directory('/out-root'),
      preflight: noPreflight,
      discardRun: noDiscard,
      createRunDir: (root) async {
        runFolders++;
        return fakeRunDir(root);
      },
      runScan: (request, _) async {
        requests.add(request);
        return outcome ?? const ScanSucceeded('/out/codecensus-report.json');
      },
      readReport: (_) async => ReportSummary.fromJson(
        detailsReportRaw('maven-springboot-${requests.last.privacy.cliValue}'),
      ),
    );
  }

  List<String> argumentsOf(ScanRequest request) =>
      ScannerProcess.arguments(request);

  group('arguments', () {
    final input = Directory('/data/in');
    final out = Directory('/out/run');

    test('--confirm-plain follows --privacy plain and only a confirmed '
        'request has it', () {
      expect(
        argumentsOf(
          ScanRequest(
            input: input,
            outDir: out,
            privacy: Privacy.plain,
            confirmPlain: true,
          ),
        ),
        [
          'scan',
          '/data/in',
          '--out',
          '/out/run',
          '--privacy',
          'plain',
          confirmFlag,
        ],
      );
    });

    test('no other request carries it', () {
      for (final privacy in Privacy.values) {
        expect(
          argumentsOf(ScanRequest(input: input, outDir: out, privacy: privacy)),
          isNot(contains(confirmFlag)),
          reason: privacy.cliValue,
        );
      }
    });

    test(
      'a confirmation for a level other than plain is not representable',
      () {
        expect(
          () => ScanRequest(
            input: input,
            outDir: out,
            privacy: Privacy.hashed,
            confirmPlain: true,
          ),
          throwsA(isA<AssertionError>()),
        );
      },
    );
  });

  group('the controller', () {
    test('every launch starts on hashed, with no confirmation', () async {
      final c = make();
      expect(c.privacy, Privacy.hashed);
      c.chooseFolder(Directory('/data/in'));
      await c.start();
      expect(requests.single.privacy, Privacy.hashed);
      expect(argumentsOf(requests.single), isNot(contains(confirmFlag)));
    });

    test('plain starts nothing and creates no folder without a '
        'confirmation', () async {
      final c = make();
      c.chooseFolder(Directory('/data/in'));
      c.choosePrivacy(Privacy.plain);
      await c.start();
      expect(requests, isEmpty);
      expect(runFolders, 0);
      expect(c.state, isA<FolderChosen>());
    });

    test('a confirmed plain scan passes --confirm-plain, then the level is '
        'hashed again', () async {
      final c = make();
      c.chooseFolder(Directory('/data/in'));
      c.choosePrivacy(Privacy.plain);
      await c.start(plainConfirmed: true);
      final args = argumentsOf(requests.single);
      expect(requests.single.privacy, Privacy.plain);
      expect(args[args.indexOf('--privacy') + 1], 'plain');
      expect(args, contains(confirmFlag));
      expect(c.state, isA<Succeeded>());
      expect(c.privacy, Privacy.hashed);
    });

    test('the confirmation covers one scan: the next plain scan needs its '
        'own', () async {
      final c = make();
      c.chooseFolder(Directory('/data/in'));
      c.choosePrivacy(Privacy.plain);
      await c.start(plainConfirmed: true);

      await c.start();
      expect(requests.last.privacy, Privacy.hashed);
      expect(argumentsOf(requests.last), isNot(contains(confirmFlag)));

      c.choosePrivacy(Privacy.plain);
      final before = requests.length;
      await c.start();
      expect(requests, hasLength(before), reason: 'no confirmation, no scan');

      await c.start(plainConfirmed: true);
      expect(argumentsOf(requests.last), contains(confirmFlag));
    });

    test('a confirmation given while hashed is ignored', () async {
      final c = make();
      c.chooseFolder(Directory('/data/in'));
      await c.start(plainConfirmed: true);
      expect(requests.single.privacy, Privacy.hashed);
      expect(requests.single.confirmPlain, isFalse);
    });

    test('aggregate is chosen per scan as well', () async {
      final c = make();
      c.chooseFolder(Directory('/data/in'));
      c.choosePrivacy(Privacy.aggregate);
      await c.start();
      expect(requests.single.privacy, Privacy.aggregate);
      expect(c.privacy, Privacy.hashed);
      await c.start();
      expect(requests.last.privacy, Privacy.hashed);
    });

    test('the level cannot change while a scan runs', () async {
      final running = Completer<ScanOutcome>();
      final c = ScanController(
        outputRoot: Directory('/out-root'),
        preflight: noPreflight,
        discardRun: noDiscard,
        createRunDir: fakeRunDir,
        runScan: (_, _) => running.future,
      );
      c.chooseFolder(Directory('/data/in'));
      final scan = c.start();
      await Future<void>.delayed(Duration.zero);
      c.choosePrivacy(Privacy.plain);
      expect(c.privacy, Privacy.hashed);
      running.complete(const ScanFailed(1));
      await scan;
    });

    test('a refused scan (checks before the scanner) also uses up the '
        'confirmation', () async {
      final c = ScanController(
        outputRoot: Directory('/out-root'),
        preflight: (_, _) async => PreflightProblem.inputMissing,
        discardRun: noDiscard,
        createRunDir: fakeRunDir,
        runScan: (_, _) async => const ScanFailed(1),
      );
      c.chooseFolder(Directory('/data/in'));
      c.choosePrivacy(Privacy.plain);
      await c.start(plainConfirmed: true);
      expect(c.state, isA<Refused>());
      expect(c.privacy, Privacy.hashed);
    });

    test('resetToDefaults after the scanner rejected its arguments (exit 2) '
        'restores hashed', () async {
      final c = make(outcome: const ScanFailed(2));
      c.chooseFolder(Directory('/data/in'));
      c.choosePrivacy(Privacy.aggregate);
      await c.start();
      expect(c.state, isA<Failed>());
      // Whatever was picked after the failure goes too.
      c.choosePrivacy(Privacy.plain);
      c.resetToDefaults();
      expect(c.privacy, Privacy.hashed);
      expect(c.state, isA<FolderChosen>());
    });
  });
}
