import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_ja.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of AppLocalizations
/// returned by `AppLocalizations.of(context)`.
///
/// Applications need to include `AppLocalizations.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'l10n/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: AppLocalizations.localizationsDelegates,
///   supportedLocales: AppLocalizations.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the AppLocalizations.supportedLocales
/// property.
abstract class AppLocalizations {
  AppLocalizations(String locale)
    : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static AppLocalizations of(BuildContext context) {
    return Localizations.of<AppLocalizations>(context, AppLocalizations)!;
  }

  static const LocalizationsDelegate<AppLocalizations> delegate =
      _AppLocalizationsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
        delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[Locale('ja')];

  /// No description provided for @appTitle.
  ///
  /// In ja, this message translates to:
  /// **'コードセンサス'**
  String get appTitle;

  /// No description provided for @chooseFolder.
  ///
  /// In ja, this message translates to:
  /// **'分析するフォルダーを選択'**
  String get chooseFolder;

  /// No description provided for @startScan.
  ///
  /// In ja, this message translates to:
  /// **'分析を開始'**
  String get startScan;

  /// No description provided for @scanning.
  ///
  /// In ja, this message translates to:
  /// **'分析中'**
  String get scanning;

  /// No description provided for @scanResult.
  ///
  /// In ja, this message translates to:
  /// **'分析結果'**
  String get scanResult;

  /// No description provided for @noFolderSelected.
  ///
  /// In ja, this message translates to:
  /// **'フォルダーが選択されていません。'**
  String get noFolderSelected;

  /// No description provided for @selectedFolder.
  ///
  /// In ja, this message translates to:
  /// **'選択したフォルダー'**
  String get selectedFolder;

  /// No description provided for @localOnlyNotice.
  ///
  /// In ja, this message translates to:
  /// **'分析はこのパソコン内で行います。結果は自動送信されません。'**
  String get localOnlyNotice;

  /// No description provided for @folderHeading.
  ///
  /// In ja, this message translates to:
  /// **'分析するフォルダー'**
  String get folderHeading;

  /// No description provided for @dropHint.
  ///
  /// In ja, this message translates to:
  /// **'ここにフォルダーをドロップするか、下のボタンで選択してください。1回に分析できるフォルダーは1つです。'**
  String get dropHint;

  /// No description provided for @dropActive.
  ///
  /// In ja, this message translates to:
  /// **'ドロップして選択'**
  String get dropActive;

  /// No description provided for @changeFolderHint.
  ///
  /// In ja, this message translates to:
  /// **'別のフォルダーをドロップするか、ボタンで選び直すと、選択を変更できます。'**
  String get changeFolderHint;

  /// No description provided for @dropRefusedNotAFolder.
  ///
  /// In ja, this message translates to:
  /// **'ファイルは分析できません。フォルダーを1つドロップしてください。'**
  String get dropRefusedNotAFolder;

  /// No description provided for @dropRefusedSeveral.
  ///
  /// In ja, this message translates to:
  /// **'複数の項目は同時に分析できません。1回に分析できるフォルダーは1つです。'**
  String get dropRefusedSeveral;

  /// No description provided for @privacyHeading.
  ///
  /// In ja, this message translates to:
  /// **'レポートに含める情報'**
  String get privacyHeading;

  /// No description provided for @privacyContents.
  ///
  /// In ja, this message translates to:
  /// **'レポートに入るのは、ファイル数、言語ごとの行数、関数の長さや複雑さなどの数値です。ソースコードの本文は入りません。'**
  String get privacyContents;

  /// No description provided for @privacyHashedLead.
  ///
  /// In ja, this message translates to:
  /// **'ファイル名やフォルダー名などの名前は「ハッシュ化」されます。元の名前に戻せない英数字の符号に置き換えるため、レポートを見ても元の名前は分かりません。符号は分析のたびに変わります。'**
  String get privacyHashedLead;

  /// No description provided for @privacyExampleTitle.
  ///
  /// In ja, this message translates to:
  /// **'例（架空のファイルです）'**
  String get privacyExampleTitle;

  /// No description provided for @privacyExampleOriginal.
  ///
  /// In ja, this message translates to:
  /// **'元のパス'**
  String get privacyExampleOriginal;

  /// No description provided for @privacyExampleReport.
  ///
  /// In ja, this message translates to:
  /// **'レポートでの表記'**
  String get privacyExampleReport;

  /// No description provided for @outputHeading.
  ///
  /// In ja, this message translates to:
  /// **'レポートの保存先'**
  String get outputHeading;

  /// No description provided for @outputLocation.
  ///
  /// In ja, this message translates to:
  /// **'保存先'**
  String get outputLocation;

  /// No description provided for @changeOutput.
  ///
  /// In ja, this message translates to:
  /// **'保存先を変更'**
  String get changeOutput;

  /// No description provided for @outputNewFolder.
  ///
  /// In ja, this message translates to:
  /// **'分析のたびに、この保存先の中に新しいフォルダーが作られます。前回の結果は上書きされません。'**
  String get outputNewFolder;

  /// No description provided for @outputRemains.
  ///
  /// In ja, this message translates to:
  /// **'アプリを閉じたあとも、保存先のフォルダーとその中のレポートファイル2つ（codecensus-report.html と codecensus-report.json）が残ります。このアプリは、選んだフォルダーの場所を記録せず、保存先のフォルダーも自動では削除しません。不要になったら、フォルダーごと削除してください。'**
  String get outputRemains;

  /// No description provided for @problemInputMissing.
  ///
  /// In ja, this message translates to:
  /// **'選んだフォルダーが見つかりません。移動または削除された可能性があります。別のフォルダーを選択してください。'**
  String get problemInputMissing;

  /// No description provided for @problemInputNotFolder.
  ///
  /// In ja, this message translates to:
  /// **'選んだ項目はフォルダーではありません。フォルダーを選択してください。'**
  String get problemInputNotFolder;

  /// No description provided for @problemInputUnreadable.
  ///
  /// In ja, this message translates to:
  /// **'選んだフォルダーを読み取れません。アクセス権限を確認するか、別のフォルダーを選択してください。'**
  String get problemInputUnreadable;

  /// No description provided for @problemOutputInsideInput.
  ///
  /// In ja, this message translates to:
  /// **'保存先が、分析するフォルダーの中にあります。レポートが分析の対象に混ざらないよう、保存先を分析するフォルダーの外に変更してください。'**
  String get problemOutputInsideInput;

  /// No description provided for @problemOutputNotWritable.
  ///
  /// In ja, this message translates to:
  /// **'保存先に書き込めません。書き込める保存先を選択してください。'**
  String get problemOutputNotWritable;

  /// No description provided for @cancelScan.
  ///
  /// In ja, this message translates to:
  /// **'分析を中止'**
  String get cancelScan;

  /// No description provided for @cancelling.
  ///
  /// In ja, this message translates to:
  /// **'中止しています'**
  String get cancelling;

  /// No description provided for @scanCancelled.
  ///
  /// In ja, this message translates to:
  /// **'分析を中止しました。もう一度分析を開始できます。'**
  String get scanCancelled;

  /// No description provided for @scanProgress.
  ///
  /// In ja, this message translates to:
  /// **'{done} / {total} ファイル'**
  String scanProgress(int done, int total);

  /// No description provided for @scannerUnavailableTitle.
  ///
  /// In ja, this message translates to:
  /// **'分析用のスキャナーを起動できません'**
  String get scannerUnavailableTitle;

  /// No description provided for @scannerUnavailableBody.
  ///
  /// In ja, this message translates to:
  /// **'このアプリに同梱されているスキャナーが見つからないか、アプリとバージョンが一致しません。アプリを再インストールしてください。'**
  String get scannerUnavailableBody;

  /// No description provided for @collectorVersion.
  ///
  /// In ja, this message translates to:
  /// **'スキャナーのバージョン'**
  String get collectorVersion;

  /// No description provided for @schemaVersion.
  ///
  /// In ja, this message translates to:
  /// **'レポート形式のバージョン'**
  String get schemaVersion;

  /// No description provided for @privacyLevel.
  ///
  /// In ja, this message translates to:
  /// **'プライバシー設定'**
  String get privacyLevel;

  /// No description provided for @filesTotal.
  ///
  /// In ja, this message translates to:
  /// **'ファイル総数'**
  String get filesTotal;

  /// No description provided for @fileCount.
  ///
  /// In ja, this message translates to:
  /// **'{count}件'**
  String fileCount(int count);

  /// No description provided for @analysisSectionTitle.
  ///
  /// In ja, this message translates to:
  /// **'分析したファイル'**
  String get analysisSectionTitle;

  /// No description provided for @analysisParsed.
  ///
  /// In ja, this message translates to:
  /// **'詳細に分析したファイル'**
  String get analysisParsed;

  /// No description provided for @analysisCountedOnly.
  ///
  /// In ja, this message translates to:
  /// **'行数などの集計のみのファイル'**
  String get analysisCountedOnly;

  /// No description provided for @analysisCountedOnlyNote.
  ///
  /// In ja, this message translates to:
  /// **'集計のみのファイルは、ファイル数と行数は数えましたが、内容の詳細な分析は行っていません。'**
  String get analysisCountedOnlyNote;

  /// No description provided for @languagesSectionTitle.
  ///
  /// In ja, this message translates to:
  /// **'言語別のファイル数'**
  String get languagesSectionTitle;

  /// No description provided for @firstPartyTitle.
  ///
  /// In ja, this message translates to:
  /// **'アプリケーションのコード'**
  String get firstPartyTitle;

  /// No description provided for @firstPartyNote.
  ///
  /// In ja, this message translates to:
  /// **'このフォルダーのために書かれたコードです。自動生成ファイルと外部ライブラリは含みません。'**
  String get firstPartyNote;

  /// No description provided for @generatedTitle.
  ///
  /// In ja, this message translates to:
  /// **'自動生成されたファイル'**
  String get generatedTitle;

  /// No description provided for @generatedNote.
  ///
  /// In ja, this message translates to:
  /// **'ツールが生成したファイルです。アプリケーションのコードとは別に数えています。'**
  String get generatedNote;

  /// No description provided for @vendoredTitle.
  ///
  /// In ja, this message translates to:
  /// **'外部ライブラリ（サードパーティ）'**
  String get vendoredTitle;

  /// No description provided for @vendoredNote.
  ///
  /// In ja, this message translates to:
  /// **'node_modules や vendor など、外部から取り込まれたコードです。アプリケーションのコードとは別に数えています。'**
  String get vendoredNote;

  /// No description provided for @columnLanguage.
  ///
  /// In ja, this message translates to:
  /// **'言語'**
  String get columnLanguage;

  /// No description provided for @columnFiles.
  ///
  /// In ja, this message translates to:
  /// **'ファイル数'**
  String get columnFiles;

  /// No description provided for @columnCode.
  ///
  /// In ja, this message translates to:
  /// **'コード'**
  String get columnCode;

  /// No description provided for @columnComments.
  ///
  /// In ja, this message translates to:
  /// **'コメント'**
  String get columnComments;

  /// No description provided for @columnBlanks.
  ///
  /// In ja, this message translates to:
  /// **'空白'**
  String get columnBlanks;

  /// No description provided for @totalRow.
  ///
  /// In ja, this message translates to:
  /// **'合計'**
  String get totalRow;

  /// No description provided for @noLanguages.
  ///
  /// In ja, this message translates to:
  /// **'言語を判別できたファイルはありません。'**
  String get noLanguages;

  /// No description provided for @omissionsSectionTitle.
  ///
  /// In ja, this message translates to:
  /// **'読み取らなかったファイル'**
  String get omissionsSectionTitle;

  /// No description provided for @skippedGroupTitle.
  ///
  /// In ja, this message translates to:
  /// **'内容を読み取らなかったファイル'**
  String get skippedGroupTitle;

  /// No description provided for @failedGroupTitle.
  ///
  /// In ja, this message translates to:
  /// **'読み取りや分析に失敗したファイル'**
  String get failedGroupTitle;

  /// No description provided for @noOmissions.
  ///
  /// In ja, this message translates to:
  /// **'すべてのファイルを読み取りました。'**
  String get noOmissions;

  /// No description provided for @unreadableDirectories.
  ///
  /// In ja, this message translates to:
  /// **'読み取れなかったフォルダー'**
  String get unreadableDirectories;

  /// No description provided for @unreadableDirectoriesNote.
  ///
  /// In ja, this message translates to:
  /// **'アクセス権限などの理由で開けなかったフォルダーです。中のファイルは数えていません。'**
  String get unreadableDirectoriesNote;

  /// No description provided for @folderCount.
  ///
  /// In ja, this message translates to:
  /// **'{count}個'**
  String folderCount(int count);

  /// No description provided for @reasonUnknownExplanation.
  ///
  /// In ja, this message translates to:
  /// **'この理由の説明は、このアプリには登録されていません。レポートの値をそのまま表示しています。'**
  String get reasonUnknownExplanation;

  /// No description provided for @skipBinaryLabel.
  ///
  /// In ja, this message translates to:
  /// **'バイナリファイル'**
  String get skipBinaryLabel;

  /// No description provided for @skipBinaryExplanation.
  ///
  /// In ja, this message translates to:
  /// **'画像や実行ファイルなど、文字として読めないファイルです。数だけを記録しました。'**
  String get skipBinaryExplanation;

  /// No description provided for @skipOversizedLabel.
  ///
  /// In ja, this message translates to:
  /// **'サイズが大きいファイル'**
  String get skipOversizedLabel;

  /// No description provided for @skipOversizedExplanation.
  ///
  /// In ja, this message translates to:
  /// **'設定されたサイズの上限を超えているため、内容を読み取りませんでした。'**
  String get skipOversizedExplanation;

  /// No description provided for @skipMinifiedLabel.
  ///
  /// In ja, this message translates to:
  /// **'圧縮されたコード'**
  String get skipMinifiedLabel;

  /// No description provided for @skipMinifiedExplanation.
  ///
  /// In ja, this message translates to:
  /// **'改行や空白を省いて圧縮されたコードです。内容は読み取りませんでした。'**
  String get skipMinifiedExplanation;

  /// No description provided for @skipSymlinkLabel.
  ///
  /// In ja, this message translates to:
  /// **'シンボリックリンク'**
  String get skipSymlinkLabel;

  /// No description provided for @skipSymlinkExplanation.
  ///
  /// In ja, this message translates to:
  /// **'別の場所を指すショートカットです。たどらずに、記録のみ行いました。'**
  String get skipSymlinkExplanation;

  /// No description provided for @skipSpecialLabel.
  ///
  /// In ja, this message translates to:
  /// **'特殊なファイル'**
  String get skipSpecialLabel;

  /// No description provided for @skipSpecialExplanation.
  ///
  /// In ja, this message translates to:
  /// **'ソケットやデバイスなど、通常のファイルではない項目です。'**
  String get skipSpecialExplanation;

  /// No description provided for @skipExcludedLabel.
  ///
  /// In ja, this message translates to:
  /// **'除外設定により対象外'**
  String get skipExcludedLabel;

  /// No description provided for @skipExcludedExplanation.
  ///
  /// In ja, this message translates to:
  /// **'指定された条件で対象から外されたため、内容を読み取りませんでした。'**
  String get skipExcludedExplanation;

  /// No description provided for @failIoLabel.
  ///
  /// In ja, this message translates to:
  /// **'読み取りに失敗'**
  String get failIoLabel;

  /// No description provided for @failIoExplanation.
  ///
  /// In ja, this message translates to:
  /// **'ファイルまたはフォルダーを読み取れませんでした。'**
  String get failIoExplanation;

  /// No description provided for @failParseLabel.
  ///
  /// In ja, this message translates to:
  /// **'解析に失敗'**
  String get failParseLabel;

  /// No description provided for @failParseExplanation.
  ///
  /// In ja, this message translates to:
  /// **'内容を解析できませんでした。'**
  String get failParseExplanation;

  /// No description provided for @failInternalLabel.
  ///
  /// In ja, this message translates to:
  /// **'内部エラー'**
  String get failInternalLabel;

  /// No description provided for @failInternalExplanation.
  ///
  /// In ja, this message translates to:
  /// **'分析中に内部エラーが発生しました。'**
  String get failInternalExplanation;

  /// No description provided for @nextStepsTitle.
  ///
  /// In ja, this message translates to:
  /// **'レポートを確認'**
  String get nextStepsTitle;

  /// No description provided for @openReport.
  ///
  /// In ja, this message translates to:
  /// **'HTMLレポートを開く'**
  String get openReport;

  /// No description provided for @openFolder.
  ///
  /// In ja, this message translates to:
  /// **'出力フォルダーを開く'**
  String get openFolder;

  /// No description provided for @outputFolder.
  ///
  /// In ja, this message translates to:
  /// **'出力フォルダー'**
  String get outputFolder;

  /// No description provided for @openFailed.
  ///
  /// In ja, this message translates to:
  /// **'開けませんでした。出力フォルダーを手動で開いてください。'**
  String get openFailed;

  /// No description provided for @sharingNotice.
  ///
  /// In ja, this message translates to:
  /// **'このアプリは、レポートをどこにも送信しません。レポートを共有する場合は、出力フォルダーのファイルを、ご自身の手で送ってください。'**
  String get sharingNotice;

  /// No description provided for @failureNextStepLabel.
  ///
  /// In ja, this message translates to:
  /// **'次の操作'**
  String get failureNextStepLabel;

  /// No description provided for @retryScan.
  ///
  /// In ja, this message translates to:
  /// **'もう一度分析する'**
  String get retryScan;

  /// No description provided for @resetSettings.
  ///
  /// In ja, this message translates to:
  /// **'設定を初期状態に戻す'**
  String get resetSettings;

  /// No description provided for @failureDetails.
  ///
  /// In ja, this message translates to:
  /// **'詳細'**
  String get failureDetails;

  /// No description provided for @failureDetailsNote.
  ///
  /// In ja, this message translates to:
  /// **'スキャナーが出力した内容です。フォルダー名などが含まれることがあります。'**
  String get failureDetailsNote;

  /// No description provided for @failureExitCode.
  ///
  /// In ja, this message translates to:
  /// **'終了コード: {code}'**
  String failureExitCode(int code);

  /// No description provided for @failureScannerMissing.
  ///
  /// In ja, this message translates to:
  /// **'分析用のスキャナーを起動できませんでした。'**
  String get failureScannerMissing;

  /// No description provided for @failureScannerMissingNext.
  ///
  /// In ja, this message translates to:
  /// **'アプリを再インストールしてください。'**
  String get failureScannerMissingNext;

  /// No description provided for @failureScanFailed.
  ///
  /// In ja, this message translates to:
  /// **'分析に失敗しました。レポートは作成されていません。'**
  String get failureScanFailed;

  /// No description provided for @failureScanFailedNext.
  ///
  /// In ja, this message translates to:
  /// **'分析するフォルダーと出力先にアクセスできるか確認して、もう一度お試しください。'**
  String get failureScanFailedNext;

  /// No description provided for @failureUsageRejected.
  ///
  /// In ja, this message translates to:
  /// **'スキャナーが分析の設定を受け付けませんでした。'**
  String get failureUsageRejected;

  /// No description provided for @failureUsageRejectedNext.
  ///
  /// In ja, this message translates to:
  /// **'設定を初期状態に戻して、もう一度お試しください。'**
  String get failureUsageRejectedNext;

  /// No description provided for @failureUnexpectedExit.
  ///
  /// In ja, this message translates to:
  /// **'スキャナーが途中で予期せず終了しました。レポートは作成されていません。'**
  String get failureUnexpectedExit;

  /// No description provided for @failureUnexpectedExitNext.
  ///
  /// In ja, this message translates to:
  /// **'もう一度お試しください。繰り返し起きる場合は、アプリを再起動してください。'**
  String get failureUnexpectedExitNext;

  /// No description provided for @failureReportMissing.
  ///
  /// In ja, this message translates to:
  /// **'分析は終了しましたが、レポートのファイルが見つかりません。'**
  String get failureReportMissing;

  /// No description provided for @failureReportMissingNext.
  ///
  /// In ja, this message translates to:
  /// **'もう一度分析してください。'**
  String get failureReportMissingNext;

  /// No description provided for @failureReportUnreadable.
  ///
  /// In ja, this message translates to:
  /// **'レポートを読み取れませんでした。'**
  String get failureReportUnreadable;

  /// No description provided for @failureReportUnreadableNext.
  ///
  /// In ja, this message translates to:
  /// **'ファイルが壊れている可能性があります。もう一度分析してください。'**
  String get failureReportUnreadableNext;

  /// No description provided for @failureReportIncompatible.
  ///
  /// In ja, this message translates to:
  /// **'レポートの形式が、このアプリに対応していません。'**
  String get failureReportIncompatible;

  /// No description provided for @failureReportIncompatibleNext.
  ///
  /// In ja, this message translates to:
  /// **'アプリとスキャナーのバージョンが一致していない可能性があります。アプリを再インストールしてください。'**
  String get failureReportIncompatibleNext;

  /// No description provided for @failurePrivacyMismatch.
  ///
  /// In ja, this message translates to:
  /// **'レポートのプライバシー設定が、指定した設定と一致しません。安全のため、結果は表示しません。'**
  String get failurePrivacyMismatch;

  /// No description provided for @failurePrivacyMismatchNext.
  ///
  /// In ja, this message translates to:
  /// **'もう一度分析してください。解決しない場合は、アプリを再インストールしてください。'**
  String get failurePrivacyMismatchNext;

  /// No description provided for @partialTitle.
  ///
  /// In ja, this message translates to:
  /// **'一部のファイルを分析できませんでした'**
  String get partialTitle;

  /// No description provided for @partialIntro.
  ///
  /// In ja, this message translates to:
  /// **'レポートは作成されました。分析できた範囲の結果を、以下で確認できます。'**
  String get partialIntro;

  /// No description provided for @partialUnreadableDirectories.
  ///
  /// In ja, this message translates to:
  /// **'アクセス権限などの理由で開けなかったフォルダーが{count}個あります。中のファイルは数えていません。'**
  String partialUnreadableDirectories(int count);

  /// No description provided for @partialIncompleteFiles.
  ///
  /// In ja, this message translates to:
  /// **'読み取りに失敗した、またはサイズの上限を超えたファイルが{count}件あります。'**
  String partialIncompleteFiles(int count);

  /// No description provided for @partialUnknownReason.
  ///
  /// In ja, this message translates to:
  /// **'理由は、下の「読み取らなかったファイル」で確認できます。'**
  String get partialUnknownReason;

  /// No description provided for @partialRecovery.
  ///
  /// In ja, this message translates to:
  /// **'フォルダーやファイルのアクセス権限を確認してから、もう一度分析すると、結果が増えることがあります。'**
  String get partialRecovery;

  /// No description provided for @completeExclusionsNote.
  ///
  /// In ja, this message translates to:
  /// **'バイナリや圧縮されたコードなど、読み取らない種類のファイルは、数だけを記録します。これは正常な動作です。'**
  String get completeExclusionsNote;
}

class _AppLocalizationsDelegate
    extends LocalizationsDelegate<AppLocalizations> {
  const _AppLocalizationsDelegate();

  @override
  Future<AppLocalizations> load(Locale locale) {
    return SynchronousFuture<AppLocalizations>(lookupAppLocalizations(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['ja'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'ja':
      return AppLocalizationsJa();
  }

  throw FlutterError(
    'AppLocalizations.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.',
  );
}
