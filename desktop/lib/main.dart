import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import 'l10n/app_localizations.dart';
import 'scan/scan_controller.dart';
import 'scan/scanner_process.dart';
import 'ui/scan_screen.dart';

void main() {
  final scanner = ScannerProcess(
    bundledScannerPath(Platform.resolvedExecutable),
  );
  runApp(
    CodecensusApp(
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
  });

  final ScanController controller;
  final FolderPicker pickFolder;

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
      home: ScanScreen(controller: controller, pickFolder: pickFolder),
    );
  }
}
