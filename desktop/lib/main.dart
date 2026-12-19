import 'dart:io';
import 'dart:ui' show AppExitResponse;

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:url_launcher/url_launcher.dart';

import 'l10n/app_localizations.dart';
import 'scan/scan_controller.dart';
import 'scan/scanner_check.dart';
import 'scan/scanner_process.dart';
import 'ui/missing_scanner_screen.dart';
import 'ui/scan_screen.dart';
import 'ui/summary_view.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final scannerPath = bundledScannerPath(Platform.resolvedExecutable);
  final scanner = ScannerProcess(scannerPath);
  runApp(
    CodecensusApp(
      scannerUsable: await bundledScannerMatches(scannerPath),
      controller: ScanController(
        runScan: scanner.run,
        newOutDir: () => Directory.systemTemp.createTemp('codecensus-'),
      ),
      pickFolder: getDirectoryPath,
    ),
  );
}

class CodecensusApp extends StatelessWidget {
  const CodecensusApp({
    super.key,
    required this.controller,
    required this.pickFolder,
    this.openLocation = launchUrl,
    this.scannerUsable = true,
  });

  final ScanController controller;
  final FolderPicker pickFolder;
  final LocationOpener openLocation;

  /// False shows the missing-scanner screen instead of the scan screen.
  final bool scannerUsable;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      onGenerateTitle: (context) => AppLocalizations.of(context).appTitle,
      localizationsDelegates: const [
        AppLocalizations.delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
      ],
      supportedLocales: AppLocalizations.supportedLocales,
      theme: ThemeData(colorSchemeSeed: Colors.indigo, useMaterial3: true),
      home: scannerUsable
          ? _CancelScanOnExit(
              controller: controller,
              child: ScanScreen(
                controller: controller,
                pickFolder: pickFolder,
                openLocation: openLocation,
              ),
            )
          : const MissingScannerScreen(),
    );
  }
}

/// Closing the window or quitting during a scan stops the scanner and waits
/// for it to exit first, so no `codecensus` process outlives the app.
class _CancelScanOnExit extends StatefulWidget {
  const _CancelScanOnExit({required this.controller, required this.child});

  final ScanController controller;
  final Widget child;

  @override
  State<_CancelScanOnExit> createState() => _CancelScanOnExitState();
}

class _CancelScanOnExitState extends State<_CancelScanOnExit> {
  late final AppLifecycleListener _listener;

  @override
  void initState() {
    super.initState();
    _listener = AppLifecycleListener(
      onExitRequested: () async {
        await widget.controller.cancel();
        return AppExitResponse.exit;
      },
    );
  }

  @override
  void dispose() {
    _listener.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
