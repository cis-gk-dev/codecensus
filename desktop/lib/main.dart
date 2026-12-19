import 'dart:io';
import 'dart:ui' show AppExitResponse;

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';
import 'package:url_launcher/url_launcher.dart';

import 'l10n/app_localizations.dart';
import 'panel_state.dart';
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
        outputRoot: await defaultOutputRoot(),
      ),
      pickFolder: forgettingPanel(getDirectoryPath),
    ),
  );
}

/// Where run folders go until the user picks another place: `codecensus` in a
/// folder the user opens themselves, so they can find a report and hand it on.
///
/// macOS uses Downloads. The Release build is sandboxed, where Documents is a
/// hidden folder inside the app's container, but `files.downloads.read-write`
/// reaches the real Downloads folder. The sandbox reports it as a symbolic
/// link inside the container, so the link is resolved: the screen then shows
/// `/Users/<name>/Downloads/codecensus`, a path the user can find. Windows has
/// no sandbox and keeps Documents. The temp folder is only the fallback when
/// the system gives no such folder.
Future<Directory> defaultOutputRoot({bool? macOS}) async {
  try {
    final base = (macOS ?? Platform.isMacOS)
        ? await getDownloadsDirectory()
        : await getApplicationDocumentsDirectory();
    if (base != null) {
      final resolved = await base.resolveSymbolicLinks();
      return Directory(p.join(resolved, 'codecensus'));
    }
  } on Object {
    // Fall through to the temp folder.
  }
  return Directory(p.join(Directory.systemTemp.path, 'codecensus'));
}

class CodecensusApp extends StatelessWidget {
  const CodecensusApp({
    super.key,
    required this.controller,
    required this.pickFolder,
    this.pickOutputFolder,
    this.openLocation = launchUrl,
    this.scannerUsable = true,
  });

  final ScanController controller;
  final FolderPicker pickFolder;

  /// Picks the output location. Defaults to [pickFolder].
  final FolderPicker? pickOutputFolder;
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
                pickOutputFolder: pickOutputFolder,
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
