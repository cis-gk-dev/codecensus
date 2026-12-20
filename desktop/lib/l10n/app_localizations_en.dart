// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for English (`en`).
class AppLocalizationsEn extends AppLocalizations {
  AppLocalizationsEn([String locale = 'en']) : super(locale);

  @override
  String get appTitle => 'Codecensus';

  @override
  String get languageSwitchLabel => 'Display language';

  @override
  String get chooseFolder => 'Choose folder';

  @override
  String get startScan => 'Start scan';

  @override
  String get scanning => 'Scanning';

  @override
  String get scanResult => 'Scan result';

  @override
  String get noFolderSelected => 'No folder is selected.';

  @override
  String get selectedFolder => 'Selected folder';

  @override
  String get localOnlyNotice => 'Runs only on this computer';

  @override
  String get folderHeading => 'Choose the folder';

  @override
  String get dropHint =>
      'Drop a folder here, or choose one below. You can scan one folder at a time.';

  @override
  String get dropActive => 'Drop to select';

  @override
  String get changeFolderHint =>
      'To change it, drop another folder or choose again.';

  @override
  String get dropRefusedNotAFolder =>
      'A file cannot be scanned. Drop one folder.';

  @override
  String get dropRefusedSeveral =>
      'Several items cannot be scanned at once. You can scan one folder at a time.';

  @override
  String get privacyHeading => 'Check what the report contains';

  @override
  String get privacyContents =>
      'The report holds numbers, such as the file count, lines per language, and the length and complexity of functions, plus the libraries in use. It never includes source code, commit messages, or the names and email addresses of authors.';

  @override
  String get privacyHashedLead =>
      'File, folder, class and function names, in-house library names and the scanned folder\'s name are each replaced by a 16-character hash that cannot be turned back into the name. The hashes change with every scan.';

  @override
  String get privacyHashedLinkable =>
      'Within one report, the same name always gets the same hash, so entries for the same file or library can be linked to each other.';

  @override
  String get privacyHashedClear =>
      'Not hashed: the names of well-known public libraries (such as jackson-databind) and all version numbers, including the project\'s own (such as 1.4.0-SNAPSHOT) and those of in-house libraries.';

  @override
  String get privacyAggregateLead =>
      'The report lists no named items (files, folders, classes, functions or in-house libraries), only totals and distributions.';

  @override
  String get privacyAggregateClear =>
      'The exception is well-known public libraries (such as jackson-databind), whose names and version numbers are included. In-house libraries are only counted.';

  @override
  String get privacyPlainLead =>
      'The report includes real names as they are: paths relative to the scanned folder, the scanned folder\'s own name, file, folder, class, function and package names, and the names and version numbers of in-house libraries. Anyone who receives the report can read them.';

  @override
  String get privacyPlainAuthors =>
      'The names and email addresses of authors are still left out.';

  @override
  String get privacyExampleAggregate =>
      'No file list (only totals such as the file count)';

  @override
  String privacyCurrent(String level) {
    return 'Next scan: $level';
  }

  @override
  String get privacyNameAggregate => 'Aggregate only';

  @override
  String get privacyNameHashed => 'Hashed';

  @override
  String get privacyNamePlain => 'Plain text';

  @override
  String get advancedSettingsTitle =>
      'Change how names appear (aggregate / plain)';

  @override
  String get advancedSettingsSubtitle =>
      'Choose how names appear in the report. You normally do not need to change this.';

  @override
  String get privacyOptionAggregate =>
      'No list of names is included, only totals.';

  @override
  String get privacyOptionHashed =>
      'Names are replaced by hashes. This is the default.';

  @override
  String get privacyOptionPlain =>
      'Real names are included as they are. You confirm before every scan.';

  @override
  String get privacyNotSaved =>
      'This setting is not saved. It goes back to hashed every time you start a scan.';

  @override
  String get plainConfirmTitle => 'Scan in plain text?';

  @override
  String get plainConfirmBody =>
      'The report will contain real paths and names as they are: folders, files, classes, functions, in-house libraries and similar. Anyone who receives the report can read them. Author names, email addresses and source code are not included.';

  @override
  String get plainConfirmAsk =>
      'Run this scan in plain text? You will be asked again next time.';

  @override
  String get plainConfirmCancel => 'Cancel';

  @override
  String get plainConfirmOk => 'Scan in plain text';

  @override
  String get privacyExampleTitle => 'Example (a made-up file)';

  @override
  String get privacyExampleOriginal => 'Original path';

  @override
  String get privacyExampleReport => 'Shown in the report';

  @override
  String get privacyExamplePath => 'customer-data/project-a/issue-invoice.java';

  @override
  String get figureHashed =>
      'Figure 1. Names are replaced by hashes (a made-up file)';

  @override
  String get figureAggregate =>
      'Figure 1. No list of names is included (a made-up file)';

  @override
  String get figurePlain =>
      'Figure 1. Names are included as they are (a made-up file)';

  @override
  String get legendReplaced => 'Replaced';

  @override
  String get legendKept => 'As is';

  @override
  String get legendOmitted => 'Left out';

  @override
  String get legendNames =>
      'File, folder, class, function and in-house library names';

  @override
  String get legendPublic => 'Public library names and version numbers';

  @override
  String get legendAuthors => 'Author names and email addresses';

  @override
  String get changeFolder => 'Change';

  @override
  String get changeFolderLabel => 'Change the folder to scan';

  @override
  String get outputAboutFiles => 'About the saved files';

  @override
  String get outputHeading => 'Check where it is saved, then start';

  @override
  String get outputLocation => 'Save to';

  @override
  String get changeOutput => 'Change save location';

  @override
  String get outputNewFolder =>
      'Each scan creates a new folder here, so earlier results are never overwritten.';

  @override
  String get outputRemains =>
      'The folder and its two report files (codecensus-report.html and codecensus-report.json) stay after you close the app. The app does not remember which folder you scanned and never deletes the save location. Delete it when you no longer need it.';

  @override
  String get osMemoryMac =>
      'macOS itself, outside this app, remembers any place you type into Go to Folder (Command+Shift+G) in the folder picker, in Finder\'s settings. This app does not delete that history.';

  @override
  String get osMemoryWindows =>
      'Windows itself, outside this app, may remember the folder picker\'s last location in your user settings (the registry). This app does not delete that record.';

  @override
  String get problemInputMissing =>
      'The selected folder cannot be found. It may have been moved or deleted. Choose another folder.';

  @override
  String get problemInputNotFolder =>
      'The selected item is not a folder. Choose a folder.';

  @override
  String get problemInputUnreadable =>
      'The selected folder cannot be read. Check the access permissions, or choose another folder.';

  @override
  String get problemOutputInsideInput =>
      'The save location is inside the folder to scan. Change the save location to somewhere outside the folder to scan, so the report is not mixed into the scan.';

  @override
  String get problemOutputNotWritable =>
      'Cannot write to the save location. Choose a save location you can write to.';

  @override
  String get cancelScan => 'Cancel scan';

  @override
  String get cancelling => 'Cancelling';

  @override
  String get scanCancelled => 'Scan cancelled';

  @override
  String scanProgress(int done, int total) {
    final intl.NumberFormat doneNumberFormat = intl.NumberFormat.decimalPattern(
      localeName,
    );
    final String doneString = doneNumberFormat.format(done);
    final intl.NumberFormat totalNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String totalString = totalNumberFormat.format(total);

    return '$doneString / $totalString files';
  }

  @override
  String get scannerUnavailableTitle => 'The scanner cannot be started';

  @override
  String get scannerUnavailableBody =>
      'The scanner bundled with this app cannot be found, or its version does not match the app. Reinstall the app.';

  @override
  String get collectorVersion => 'Scanner version';

  @override
  String get schemaVersion => 'Report format version';

  @override
  String get privacyLevel => 'Privacy level';

  @override
  String get filesTotal => 'Total files';

  @override
  String fileCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count files',
      one: '1 file',
    );
    return '$_temp0';
  }

  @override
  String get analysisSectionTitle => 'Scanned files';

  @override
  String get analysisParsed => 'Files analyzed in detail';

  @override
  String get analysisCountedOnly => 'Files with counts only';

  @override
  String get analysisCountedOnlyNote =>
      'For files with counts only, the file count and line counts were tallied, but the content was not analyzed in detail.';

  @override
  String get languagesSectionTitle => 'Files by language';

  @override
  String get firstPartyTitle => 'Application code';

  @override
  String get firstPartyNote =>
      'Code written for this folder. Generated files and external libraries are not included.';

  @override
  String get generatedTitle => 'Generated files';

  @override
  String get generatedNote =>
      'Files produced by tools. They are counted separately from the application code.';

  @override
  String get vendoredTitle => 'External libraries (third party)';

  @override
  String get vendoredNote =>
      'Code brought in from outside, such as node_modules or vendor. It is counted separately from the application code.';

  @override
  String get columnLanguage => 'Language';

  @override
  String get columnFiles => 'Files';

  @override
  String get columnCode => 'Code';

  @override
  String get columnComments => 'Comments';

  @override
  String get columnBlanks => 'Blanks';

  @override
  String get totalRow => 'Total';

  @override
  String get noLanguages => 'No file had a language that could be identified.';

  @override
  String get omissionsSectionTitle => 'Files that were not read';

  @override
  String get skippedGroupTitle => 'Files whose content was not read';

  @override
  String get failedGroupTitle => 'Files that failed to be read or analyzed';

  @override
  String get noOmissions => 'All files were read.';

  @override
  String get unreadableDirectories => 'Folders that could not be read';

  @override
  String get unreadableDirectoriesNote =>
      'Folders that could not be opened, for reasons such as access permissions. The files inside were not counted.';

  @override
  String folderCount(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count folders',
      one: '1 folder',
    );
    return '$_temp0';
  }

  @override
  String get reasonUnknownExplanation =>
      'This app has no explanation registered for this reason. The value from the report is shown as it is.';

  @override
  String get skipBinaryLabel => 'Binary files';

  @override
  String get skipBinaryExplanation =>
      'Files that cannot be read as text, such as images and executables. Only their number was recorded.';

  @override
  String get skipOversizedLabel => 'Large files';

  @override
  String get skipOversizedExplanation =>
      'The content was not read because the file is over the configured size limit.';

  @override
  String get skipMinifiedLabel => 'Minified code';

  @override
  String get skipMinifiedExplanation =>
      'Code compressed by removing line breaks and whitespace. The content was not read.';

  @override
  String get skipSymlinkLabel => 'Symbolic links';

  @override
  String get skipSymlinkExplanation =>
      'Shortcuts that point to another location. They were recorded but not followed.';

  @override
  String get skipSpecialLabel => 'Special files';

  @override
  String get skipSpecialExplanation =>
      'Items that are not regular files, such as sockets and devices.';

  @override
  String get skipExcludedLabel => 'Excluded by settings';

  @override
  String get skipExcludedExplanation =>
      'The content was not read because the file was excluded by the specified conditions.';

  @override
  String get skipGitignoredLabel => 'Excluded by .gitignore';

  @override
  String get skipGitignoredExplanation =>
      'The content was not read because .gitignore excludes the file, such as build output or node_modules.';

  @override
  String get failIoLabel => 'Failed to read';

  @override
  String get failIoExplanation => 'The file or folder could not be read.';

  @override
  String get failParseLabel => 'Failed to parse';

  @override
  String get failParseExplanation => 'The content could not be parsed.';

  @override
  String get failInternalLabel => 'Internal error';

  @override
  String get failInternalExplanation =>
      'An internal error occurred during the scan.';

  @override
  String get viewSummary => 'Summary';

  @override
  String get viewDetails => 'Details';

  @override
  String get detailsTitle => 'Details (for IT and information security staff)';

  @override
  String get detailsIntro =>
      'You can check what this scan collected and the identifiers that the report contains. Values are shown as they appear in the report. This app does not turn the counts into scores or verdicts.';

  @override
  String get detailsLoading => 'Loading the report';

  @override
  String get detailsLoadFailed =>
      'The report could not be loaded. Check codecensus-report.json in the output folder.';

  @override
  String get metaTitle => 'Scan information';

  @override
  String get metaScanTime => 'Scan time (UTC)';

  @override
  String get metaHost => 'OS that ran the scan';

  @override
  String get metaDuration => 'Duration';

  @override
  String durationMs(int ms) {
    final intl.NumberFormat msNumberFormat = intl.NumberFormat.decimalPattern(
      localeName,
    );
    final String msString = msNumberFormat.format(ms);

    return '$msString ms';
  }

  @override
  String get metaSettings => 'Scan settings';

  @override
  String get metaRootCount => 'Number of folders scanned';

  @override
  String get metaMaxFileSize =>
      'File size limit (content of larger files is not read)';

  @override
  String byteCount(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countString bytes';
  }

  @override
  String get privacyAggregateDescription =>
      'Aggregate only (aggregate): the names of files, folders, classes, functions and in-house libraries are not included in the report. The names of well-known public libraries and version numbers are recorded as they are.';

  @override
  String get privacyHashedDescription =>
      'Hashed (hashed): file paths, names and similar values are recorded as hash values. The names of well-known public libraries and version numbers are recorded as they are.';

  @override
  String get privacyPlainDescription =>
      'Plain text (plain): paths relative to the scanned folder, and the real names, are recorded as they are. The names and email addresses of authors are not recorded.';

  @override
  String get tableSearchHint => 'Search the items shown';

  @override
  String tableRowCount(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString items',
      one: '1 item',
    );
    return '$_temp0';
  }

  @override
  String tableRowsShown(int shown, int total) {
    final intl.NumberFormat shownNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String shownString = shownNumberFormat.format(shown);
    final intl.NumberFormat totalNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String totalString = totalNumberFormat.format(total);

    String _temp0 = intl.Intl.pluralLogic(
      total,
      locale: localeName,
      other: '$totalString items',
      one: '1 item',
    );
    return '$shownString / $_temp0';
  }

  @override
  String get tableNoMatch => 'No rows match the search.';

  @override
  String tableGridLabel(String title) {
    return '$title (scroll with the arrow keys)';
  }

  @override
  String get tableEmptyCell => '—';

  @override
  String get columnIdentifier => 'Identifier';

  @override
  String get columnStatus => 'Status';

  @override
  String get columnReason => 'Reason';

  @override
  String get columnSyntaxErrors => 'Syntax errors';

  @override
  String get syntaxErrorsYes => 'Yes';

  @override
  String get columnLibrary => 'Library';

  @override
  String get columnRole => 'Role';

  @override
  String get columnScope => 'Scope';

  @override
  String get columnVersion => 'Version';

  @override
  String get columnVersionStatus => 'Version stated';

  @override
  String get columnBuildSystem => 'Build system';

  @override
  String get columnManifest => 'Declared in';

  @override
  String get columnPlatform => 'Platform';

  @override
  String get columnKind => 'Kind';

  @override
  String get columnCategory => 'Category';

  @override
  String get columnName => 'Name';

  @override
  String get columnEvidence => 'Detections';

  @override
  String get columnOccurrences => 'Occurrences';

  @override
  String get columnSecretKind => 'Kind';

  @override
  String get valueNotInReport => '(not in the report)';

  @override
  String versionRange(String min, String max) {
    return '$min to $max';
  }

  @override
  String versionRangeOpen(String min) {
    return '$min or later';
  }

  @override
  String versionRangeMaxOnly(String max) {
    return 'up to $max';
  }

  @override
  String get versionMaxInclusive => '(upper bound included)';

  @override
  String get coverageTableTitle => 'Per-file records';

  @override
  String get coverageTableNote =>
      'The values in the table are the names of the status and reason as written in the report. The meaning of each reason is explained under \"Files that were not read\" in the summary.';

  @override
  String coverageAggregateExplanation(int total) {
    final intl.NumberFormat totalNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String totalString = totalNumberFormat.format(total);

    String _temp0 = intl.Intl.pluralLogic(
      total,
      locale: localeName,
      other: '$totalString files',
      one: '1 file',
    );
    return 'The privacy level is aggregate, so the report does not contain per-file records. The total number of files is $_temp0. The breakdown counts are in the summary.';
  }

  @override
  String get coverageEmpty => 'There are no file records.';

  @override
  String get dependenciesTableTitle => 'Dependencies';

  @override
  String get dependenciesTableNote =>
      'A list of declarations written in build files. The versions that are actually installed are not shown here.';

  @override
  String get dependenciesIdentifierNote =>
      'Public libraries are shown by name, and all others by identifier (hash).';

  @override
  String get dependenciesAggregateExplanation =>
      'The privacy level is aggregate, so the declaring file and the names and identifiers of non-public libraries are not in the report. The list holds only declarations of public libraries; for all other declarations, only the count is recorded.';

  @override
  String get dependenciesVisibilityTitle =>
      'Breakdown of declarations (including those not in the list)';

  @override
  String get visibilityPublic => 'Public libraries';

  @override
  String get visibilityDeclaredInScan => 'Declared within the scan';

  @override
  String get visibilityNotPublic => 'Not public';

  @override
  String get dependenciesEmpty => 'There are no dependency declarations.';

  @override
  String get runtimesTableTitle => 'Runtimes';

  @override
  String get runtimesTableNote =>
      'The versions of languages and runtimes that build files specify.';

  @override
  String get runtimesAggregateExplanation =>
      'The privacy level is aggregate, so the declaring file is not in the report.';

  @override
  String get runtimesEmpty => 'No runtime is declared in the build files.';

  @override
  String get touchpointsTableTitle => 'External connections';

  @override
  String get touchpointsTableNote =>
      'The result of counting references to databases, message queues, HTTP clients, cloud SDKs, configuration keys and similar in source code and configuration files. Items with no detection are not shown. Connection addresses and actual network traffic are not in the report.';

  @override
  String get touchpointsEmpty => 'No external connections were detected.';

  @override
  String get secretsTitle => 'Number of secrets detected';

  @override
  String get secretsNote =>
      'The detected values, parts of them and their locations are not in the report or on this screen. Only counts are shown.';

  @override
  String get secretsFilesScanned => 'Files checked';

  @override
  String get secretsFilesWith =>
      'Files containing strings that look like secrets';

  @override
  String get secretsTotal => 'Total detections';

  @override
  String get secretsNone => 'The number of detections is 0.';

  @override
  String get limitsTitle => 'Limits of static analysis';

  @override
  String get limitsBody =>
      'This report is the result of reading source code and build settings without running them. A count is the number of descriptions that were found. It is not an assessment of vulnerabilities, compliance, safety, cost or risk. Values assembled dynamically, runtime configuration and dependencies decided after the build are not reflected. A count of 0 does not prove that something does not exist.';

  @override
  String get otherSectionsTitle => 'Other sections';

  @override
  String get otherSectionsBody =>
      'Sections not shown here, such as code structure and metrics, can be viewed in the HTML report. The JSON and the HTML are saved in the same output folder, and this app does not change them.';

  @override
  String get nextStepsTitle => 'View the report';

  @override
  String get openReport => 'Open the HTML report';

  @override
  String get openFolder => 'Open the output folder';

  @override
  String get outputFolder => 'Output folder';

  @override
  String get openFailed =>
      'Could not open it. Open the output folder manually.';

  @override
  String get sharingNotice =>
      'This app does not send the report anywhere. If you share the report, send the files in the output folder yourself.';

  @override
  String get failureNextStepLabel => 'Next step';

  @override
  String get retryScan => 'Scan again';

  @override
  String get resetSettings => 'Reset settings to defaults';

  @override
  String get failureDetails => 'Details';

  @override
  String get failureDetailsNote =>
      'This is what the scanner printed. It may contain folder names and similar.';

  @override
  String failureExitCode(int code) {
    return 'Exit code: $code';
  }

  @override
  String get failureScannerMissing => 'The scanner could not be started.';

  @override
  String get failureScannerMissingNext => 'Reinstall the app.';

  @override
  String get failureScanFailed => 'The scan failed. No report was created.';

  @override
  String get failureScanFailedNext =>
      'Check that you can access the folder to scan and the save location, then try again.';

  @override
  String get failureUsageRejected =>
      'The scanner did not accept the scan settings.';

  @override
  String get failureUsageRejectedNext =>
      'Reset the settings to their defaults and try again.';

  @override
  String get failureUnexpectedExit =>
      'The scanner stopped unexpectedly. No report was created.';

  @override
  String get failureUnexpectedExitNext =>
      'Try again. If it keeps happening, restart the app.';

  @override
  String get failureReportMissing =>
      'The scan finished, but the report files cannot be found.';

  @override
  String get failureReportMissingNext => 'Scan again.';

  @override
  String get failureReportUnreadable => 'The report could not be read.';

  @override
  String get failureReportUnreadableNext =>
      'The file may be damaged. Scan again.';

  @override
  String get failureReportIncompatible =>
      'The report format is not supported by this app.';

  @override
  String get failureReportIncompatibleNext =>
      'The app and the scanner may be different versions. Reinstall the app.';

  @override
  String get failurePrivacyMismatch =>
      'The privacy level in the report does not match the level you chose. For safety, the result is not shown.';

  @override
  String get failurePrivacyMismatchNext =>
      'Scan again. If that does not fix it, reinstall the app.';

  @override
  String get partialTitle => 'Some files could not be scanned';

  @override
  String get partialIntro =>
      'The report was created. You can check the results for the part that could be scanned below.';

  @override
  String partialUnreadableDirectories(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count folders',
      one: '1 folder',
    );
    return '$_temp0 could not be opened, for reasons such as access permissions. The files inside were not counted.';
  }

  @override
  String partialIncompleteFiles(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count files',
      one: '1 file',
    );
    return '$_temp0 failed to be read or went over the size limit.';
  }

  @override
  String get partialUnknownReason =>
      'You can check the reasons under \"Files that were not read\" below.';

  @override
  String get partialRecovery =>
      'Check the access permissions of the folders and files, then scan again. You may get more results.';

  @override
  String get completeExclusionsNote =>
      'For kinds of files that are not read, such as binaries and minified code, only the number is recorded. This is normal.';

  @override
  String get dropTitle => 'Drop a folder here';

  @override
  String get dropOr => 'or';

  @override
  String get namesLabel => 'Names';

  @override
  String get levelHashed => 'Hashed';

  @override
  String get levelAggregate => 'Totals only';

  @override
  String get levelPlain => 'As is';

  @override
  String get levelHashedHint => 'Names become codes (recommended)';

  @override
  String get levelAggregateHint => 'No list of names';

  @override
  String get levelPlainHint => 'Real names are included';

  @override
  String get aboutNames => 'About names';

  @override
  String get aboutOutput => 'About the save location';

  @override
  String get changeShort => 'Change';

  @override
  String get closeDialog => 'Close';

  @override
  String get doneTitle => 'Scan complete';

  @override
  String get statFiles => 'files';

  @override
  String get statLines => 'lines of code';

  @override
  String get statLanguages => 'languages';

  @override
  String moreLanguages(int count) {
    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$count more languages',
      one: '1 more language',
    );
    return '$_temp0';
  }

  @override
  String linesShort(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    String _temp0 = intl.Intl.pluralLogic(
      count,
      locale: localeName,
      other: '$countString lines',
      one: '1 line',
    );
    return '$_temp0';
  }

  @override
  String get partialShort => 'Some files could not be read';

  @override
  String get showDetails => 'Details';

  @override
  String get newScan => 'New scan';

  @override
  String get backToSetup => 'Back';
}
