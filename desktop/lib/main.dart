import 'dart:io';
import 'dart:ui' show AppExitResponse;

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';
import 'package:url_launcher/url_launcher.dart';

import 'app_language.dart';
import 'l10n/app_localizations.dart';
import 'panel_state.dart';
import 'scan/scan_controller.dart';
import 'scan/scanner_check.dart';
import 'scan/scanner_process.dart';
import 'ui/app_theme.dart';
import 'ui/missing_scanner_screen.dart';
import 'ui/scan_screen.dart';
import 'ui/summary_view.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final scannerPath = bundledScannerPath(Platform.resolvedExecutable);
  final scanner = ScannerProcess(scannerPath);
  final language = await loadLanguage();
  await language.applyNative();
  runApp(
    CodecensusApp(
      language: language,
      scannerUsable: await bundledScannerMatches(scannerPath),
      controller: ScanController(
        runScan: scanner.run,
        outputRoot: await defaultOutputRoot(),
      ),
      pickFolder: forgettingPanel(getDirectoryPath),
    ),
  );
}

/// The saved language choice, with the store that keeps it. A missing or
/// unreadable file starts in Japanese, and so does a system with no support
/// folder (the choice then lasts until quit).
Future<LanguageController> loadLanguage({
  Future<Directory> Function() supportFolder = getApplicationSupportDirectory,
  Future<void> Function(AppLanguage language) onChanged = setNativeMenuLanguage,
}) async {
  try {
    final store = LanguageStore.inSupportFolder(await supportFolder());
    return LanguageController(
      initial: await store.load(),
      store: store,
      onChanged: onChanged,
    );
  } on Object {
    return LanguageController(onChanged: onChanged);
  }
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

class CodecensusApp extends StatefulWidget {
  const CodecensusApp({
    super.key,
    required this.controller,
    required this.pickFolder,
    this.language,
    this.pickOutputFolder,
    this.openLocation = launchUrl,
    this.scannerUsable = true,
  });

  final ScanController controller;
  final FolderPicker pickFolder;

  /// The language on screen. Defaults to an unsaved Japanese one.
  final LanguageController? language;

  /// Picks the output location. Defaults to [pickFolder].
  final FolderPicker? pickOutputFolder;
  final LocationOpener openLocation;

  /// False shows the missing-scanner screen instead of the scan screen.
  final bool scannerUsable;

  @override
  State<CodecensusApp> createState() => _CodecensusAppState();
}

class _CodecensusAppState extends State<CodecensusApp> {
  late final LanguageController _ownLanguage = LanguageController();

  LanguageController get _language => widget.language ?? _ownLanguage;

  @override
  void dispose() {
    _ownLanguage.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    // Only the locale changes with the language. The home widget, and so the
    // scan screen's state and the controller, stay as they are.
    return ListenableBuilder(
      listenable: _language,
      builder: (context, _) => MaterialApp(
        debugShowCheckedModeBanner: false,
        onGenerateTitle: (context) => AppLocalizations.of(context).appTitle,
        locale: _language.value.locale,
        localizationsDelegates: const [
          AppLocalizations.delegate,
          GlobalMaterialLocalizations.delegate,
          GlobalWidgetsLocalizations.delegate,
          GlobalCupertinoLocalizations.delegate,
        ],
        supportedLocales: AppLocalizations.supportedLocales,
        theme: appTheme(),
        // Only a system that asks for more contrast changes the colors: the
        // app has no dark theme of its own, so a dark system without it keeps
        // the light one.
        highContrastTheme: appTheme(highContrast: true),
        highContrastDarkTheme: appTheme(
          brightness: Brightness.dark,
          highContrast: true,
        ),
        home: widget.scannerUsable
            ? _CancelScanOnExit(
                controller: widget.controller,
                child: ScanScreen(
                  controller: widget.controller,
                  language: _language,
                  pickFolder: widget.pickFolder,
                  pickOutputFolder: widget.pickOutputFolder,
                  openLocation: widget.openLocation,
                ),
              )
            : MissingScannerScreen(language: _language),
      ),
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
