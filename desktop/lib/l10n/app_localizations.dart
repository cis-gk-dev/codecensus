import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_en.dart';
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
  static const List<Locale> supportedLocales = <Locale>[
    Locale('en'),
    Locale('ja'),
  ];

  /// No description provided for @appTitle.
  ///
  /// In ja, this message translates to:
  /// **'コードセンサス'**
  String get appTitle;

  /// No description provided for @languageSwitchLabel.
  ///
  /// In ja, this message translates to:
  /// **'表示言語'**
  String get languageSwitchLabel;

  /// No description provided for @chooseFolder.
  ///
  /// In ja, this message translates to:
  /// **'フォルダーを選ぶ'**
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
  /// **'このパソコンの中だけで分析します'**
  String get localOnlyNotice;

  /// No description provided for @folderHeading.
  ///
  /// In ja, this message translates to:
  /// **'分析するフォルダーを選ぶ'**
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
  /// **'レポートに入る内容を確かめる'**
  String get privacyHeading;

  /// No description provided for @privacyContents.
  ///
  /// In ja, this message translates to:
  /// **'レポートに入るのは、ファイル数、言語ごとの行数、関数の長さや複雑さなどの数値と、使用しているライブラリの情報です。ソースコードの本文は入りません。コミットメッセージと、作成者の名前とメールアドレスも、どの設定でも入りません。'**
  String get privacyContents;

  /// No description provided for @privacyHashedLead.
  ///
  /// In ja, this message translates to:
  /// **'ファイル名、フォルダー名、クラス名、関数名、社内ライブラリの名前、分析したフォルダーの名前は「ハッシュ化」されます。元の名前に戻せない16桁の英数字の符号に置き換えるため、レポートを見ても元の名前は分かりません。符号は分析のたびに変わります。'**
  String get privacyHashedLead;

  /// No description provided for @privacyHashedLinkable.
  ///
  /// In ja, this message translates to:
  /// **'ただし、同じレポートの中では、同じ名前に同じ符号が付きます。繰り返し出てくる符号は同じファイルや同じライブラリだと分かるため、互いに結び付けて読めます。'**
  String get privacyHashedLinkable;

  /// No description provided for @privacyHashedClear.
  ///
  /// In ja, this message translates to:
  /// **'次のものは、ハッシュ化されずにそのまま入ります。公開されている一般的なライブラリの名前（例: jackson-databind）と、バージョン番号です。バージョン番号には、このプロジェクト自身のもの（例: 1.4.0-SNAPSHOT）と、社内ライブラリのものも含まれます。'**
  String get privacyHashedClear;

  /// No description provided for @privacyAggregateLead.
  ///
  /// In ja, this message translates to:
  /// **'ファイル、フォルダー、クラス、関数、社内ライブラリなど、名前のあるものの一覧は、レポートに入りません。入るのは、合計や分布などの集計値だけです。'**
  String get privacyAggregateLead;

  /// No description provided for @privacyAggregateClear.
  ///
  /// In ja, this message translates to:
  /// **'例外として、公開されている一般的なライブラリの名前（例: jackson-databind）と、そのバージョン番号は、そのまま入ります。社内ライブラリは、件数だけが入ります。'**
  String get privacyAggregateClear;

  /// No description provided for @privacyPlainLead.
  ///
  /// In ja, this message translates to:
  /// **'分析したフォルダーからの相対パス、分析したフォルダー自身の名前、ファイル名、フォルダー名、クラス名、関数名、パッケージ名、社内ライブラリの名前とバージョン番号が、そのまま入ります。レポートを受け取った人は、これらを読めます。'**
  String get privacyPlainLead;

  /// No description provided for @privacyPlainAuthors.
  ///
  /// In ja, this message translates to:
  /// **'作成者（コミットした人）の名前とメールアドレスは、平文でも入りません。'**
  String get privacyPlainAuthors;

  /// No description provided for @privacyExampleAggregate.
  ///
  /// In ja, this message translates to:
  /// **'ファイルの一覧は入りません（ファイル数などの合計だけが入ります）'**
  String get privacyExampleAggregate;

  /// No description provided for @privacyCurrent.
  ///
  /// In ja, this message translates to:
  /// **'次の分析の設定: {level}'**
  String privacyCurrent(String level);

  /// No description provided for @privacyNameAggregate.
  ///
  /// In ja, this message translates to:
  /// **'集計のみ（aggregate）'**
  String get privacyNameAggregate;

  /// No description provided for @privacyNameHashed.
  ///
  /// In ja, this message translates to:
  /// **'ハッシュ化（hashed）'**
  String get privacyNameHashed;

  /// No description provided for @privacyNamePlain.
  ///
  /// In ja, this message translates to:
  /// **'平文（plain）'**
  String get privacyNamePlain;

  /// No description provided for @advancedSettingsTitle.
  ///
  /// In ja, this message translates to:
  /// **'名前の扱いを変える（集計のみ／平文）'**
  String get advancedSettingsTitle;

  /// No description provided for @advancedSettingsSubtitle.
  ///
  /// In ja, this message translates to:
  /// **'通常は変更する必要はありません。ここでレポートの名前の扱いを選べます。'**
  String get advancedSettingsSubtitle;

  /// No description provided for @privacyOptionAggregate.
  ///
  /// In ja, this message translates to:
  /// **'名前の一覧を入れず、集計値だけを入れます。'**
  String get privacyOptionAggregate;

  /// No description provided for @privacyOptionHashed.
  ///
  /// In ja, this message translates to:
  /// **'名前を符号に置き換えます。標準の設定です。'**
  String get privacyOptionHashed;

  /// No description provided for @privacyOptionPlain.
  ///
  /// In ja, this message translates to:
  /// **'実際の名前をそのまま入れます。分析のたびに確認します。'**
  String get privacyOptionPlain;

  /// No description provided for @privacyNotSaved.
  ///
  /// In ja, this message translates to:
  /// **'この設定は保存されません。分析を始めるたびに、ハッシュ化に戻ります。'**
  String get privacyNotSaved;

  /// No description provided for @plainConfirmTitle.
  ///
  /// In ja, this message translates to:
  /// **'平文で分析しますか？'**
  String get plainConfirmTitle;

  /// No description provided for @plainConfirmBody.
  ///
  /// In ja, this message translates to:
  /// **'レポートに、実際のファイルパス、フォルダー名、ファイル名、クラス名、関数名、社内ライブラリの名前などがそのまま入ります。レポートを受け取った人は、これらを読めます。作成者の名前とメールアドレス、ソースコードの本文は入りません。'**
  String get plainConfirmBody;

  /// No description provided for @plainConfirmAsk.
  ///
  /// In ja, this message translates to:
  /// **'この分析を平文で行いますか？ 次の分析では、改めて確認します。'**
  String get plainConfirmAsk;

  /// No description provided for @plainConfirmCancel.
  ///
  /// In ja, this message translates to:
  /// **'キャンセル'**
  String get plainConfirmCancel;

  /// No description provided for @plainConfirmOk.
  ///
  /// In ja, this message translates to:
  /// **'平文で分析する'**
  String get plainConfirmOk;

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

  /// No description provided for @privacyExamplePath.
  ///
  /// In ja, this message translates to:
  /// **'顧客資料/案件A/請求書発行.java'**
  String get privacyExamplePath;

  /// No description provided for @figureHashed.
  ///
  /// In ja, this message translates to:
  /// **'図1　名前はハッシュに置き換わります（架空のファイルの例）'**
  String get figureHashed;

  /// No description provided for @figureAggregate.
  ///
  /// In ja, this message translates to:
  /// **'図1　名前の一覧は入りません（架空のファイルの例）'**
  String get figureAggregate;

  /// No description provided for @figurePlain.
  ///
  /// In ja, this message translates to:
  /// **'図1　名前はそのまま入ります（架空のファイルの例）'**
  String get figurePlain;

  /// No description provided for @legendReplaced.
  ///
  /// In ja, this message translates to:
  /// **'置き換え'**
  String get legendReplaced;

  /// No description provided for @legendKept.
  ///
  /// In ja, this message translates to:
  /// **'そのまま'**
  String get legendKept;

  /// No description provided for @legendOmitted.
  ///
  /// In ja, this message translates to:
  /// **'入らない'**
  String get legendOmitted;

  /// No description provided for @legendNames.
  ///
  /// In ja, this message translates to:
  /// **'ファイル・フォルダー・クラス・関数・社内ライブラリの名前'**
  String get legendNames;

  /// No description provided for @legendPublic.
  ///
  /// In ja, this message translates to:
  /// **'公開ライブラリの名前とバージョン番号'**
  String get legendPublic;

  /// No description provided for @legendAuthors.
  ///
  /// In ja, this message translates to:
  /// **'作成者の名前とメールアドレス'**
  String get legendAuthors;

  /// No description provided for @changeFolder.
  ///
  /// In ja, this message translates to:
  /// **'変更'**
  String get changeFolder;

  /// No description provided for @changeFolderLabel.
  ///
  /// In ja, this message translates to:
  /// **'分析するフォルダーを変更'**
  String get changeFolderLabel;

  /// No description provided for @outputAboutFiles.
  ///
  /// In ja, this message translates to:
  /// **'保存したファイルについて'**
  String get outputAboutFiles;

  /// No description provided for @outputHeading.
  ///
  /// In ja, this message translates to:
  /// **'保存先を確かめて開始する'**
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

  /// No description provided for @osMemoryMac.
  ///
  /// In ja, this message translates to:
  /// **'ただし、macOSのフォルダー選択画面の「フォルダへ移動」（Command+Shift+G）に入力した場所は、macOS自身がFinderの設定に履歴として残します。この履歴はこのアプリの外にあり、このアプリは消しません。'**
  String get osMemoryMac;

  /// No description provided for @osMemoryWindows.
  ///
  /// In ja, this message translates to:
  /// **'ただし、Windowsのフォルダー選択画面は、最後に開いた場所をWindows自身がユーザーの設定（レジストリ）に残すことがあります。この記録はこのアプリの外にあり、このアプリは消しません。'**
  String get osMemoryWindows;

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
  /// **'分析を中止しました'**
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

  /// No description provided for @skipGitignoredLabel.
  ///
  /// In ja, this message translates to:
  /// **'.gitignore で除外'**
  String get skipGitignoredLabel;

  /// No description provided for @skipGitignoredExplanation.
  ///
  /// In ja, this message translates to:
  /// **'.gitignore で除外されたファイル(ビルド成果物や node_modules など)のため、内容を読み取りませんでした。'**
  String get skipGitignoredExplanation;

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

  /// No description provided for @viewSummary.
  ///
  /// In ja, this message translates to:
  /// **'サマリー'**
  String get viewSummary;

  /// No description provided for @viewDetails.
  ///
  /// In ja, this message translates to:
  /// **'詳細'**
  String get viewDetails;

  /// No description provided for @detailsTitle.
  ///
  /// In ja, this message translates to:
  /// **'詳細（情報システム・情報セキュリティ担当者向け）'**
  String get detailsTitle;

  /// No description provided for @detailsIntro.
  ///
  /// In ja, this message translates to:
  /// **'このスキャンが収集した内容と、レポートに含まれる識別子を確認できます。値はレポートの記載のままです。このアプリは、件数から得点や判定を作りません。'**
  String get detailsIntro;

  /// No description provided for @detailsLoading.
  ///
  /// In ja, this message translates to:
  /// **'レポートを読み込んでいます'**
  String get detailsLoading;

  /// No description provided for @detailsLoadFailed.
  ///
  /// In ja, this message translates to:
  /// **'レポートを読み込めませんでした。出力フォルダーの codecensus-report.json を確認してください。'**
  String get detailsLoadFailed;

  /// No description provided for @metaTitle.
  ///
  /// In ja, this message translates to:
  /// **'スキャンの情報'**
  String get metaTitle;

  /// No description provided for @metaScanTime.
  ///
  /// In ja, this message translates to:
  /// **'スキャン日時（UTC）'**
  String get metaScanTime;

  /// No description provided for @metaHost.
  ///
  /// In ja, this message translates to:
  /// **'スキャンを実行したOS'**
  String get metaHost;

  /// No description provided for @metaDuration.
  ///
  /// In ja, this message translates to:
  /// **'所要時間'**
  String get metaDuration;

  /// No description provided for @durationMs.
  ///
  /// In ja, this message translates to:
  /// **'{ms}ミリ秒'**
  String durationMs(int ms);

  /// No description provided for @metaSettings.
  ///
  /// In ja, this message translates to:
  /// **'スキャンの設定'**
  String get metaSettings;

  /// No description provided for @metaRootCount.
  ///
  /// In ja, this message translates to:
  /// **'スキャン対象のフォルダー数'**
  String get metaRootCount;

  /// No description provided for @metaMaxFileSize.
  ///
  /// In ja, this message translates to:
  /// **'ファイルサイズの上限（超えると内容を読み取りません）'**
  String get metaMaxFileSize;

  /// No description provided for @byteCount.
  ///
  /// In ja, this message translates to:
  /// **'{count}バイト'**
  String byteCount(int count);

  /// No description provided for @privacyAggregateDescription.
  ///
  /// In ja, this message translates to:
  /// **'集計のみ（aggregate）: ファイル、フォルダー、クラス、関数、社内ライブラリの名前は、レポートに含まれません。公開されている一般的なライブラリの名前と、バージョン番号は、そのまま記録されます。'**
  String get privacyAggregateDescription;

  /// No description provided for @privacyHashedDescription.
  ///
  /// In ja, this message translates to:
  /// **'ハッシュ化（hashed）: ファイルのパスや名前などは、ハッシュ値で記録されます。公開されている一般的なライブラリの名前と、バージョン番号は、そのまま記録されます。'**
  String get privacyHashedDescription;

  /// No description provided for @privacyPlainDescription.
  ///
  /// In ja, this message translates to:
  /// **'平文（plain）: スキャン対象のフォルダーからの相対パスと、実際の名前が、そのまま記録されます。作成者の名前とメールアドレスは記録されません。'**
  String get privacyPlainDescription;

  /// No description provided for @tableSearchHint.
  ///
  /// In ja, this message translates to:
  /// **'表示中の項目から検索'**
  String get tableSearchHint;

  /// No description provided for @tableRowCount.
  ///
  /// In ja, this message translates to:
  /// **'{count}件'**
  String tableRowCount(int count);

  /// No description provided for @tableRowsShown.
  ///
  /// In ja, this message translates to:
  /// **'{shown} / {total}件'**
  String tableRowsShown(int shown, int total);

  /// No description provided for @tableNoMatch.
  ///
  /// In ja, this message translates to:
  /// **'検索に一致する行はありません。'**
  String get tableNoMatch;

  /// No description provided for @tableGridLabel.
  ///
  /// In ja, this message translates to:
  /// **'{title}（上下左右の矢印キーでスクロール）'**
  String tableGridLabel(String title);

  /// No description provided for @tableEmptyCell.
  ///
  /// In ja, this message translates to:
  /// **'—'**
  String get tableEmptyCell;

  /// No description provided for @columnIdentifier.
  ///
  /// In ja, this message translates to:
  /// **'識別子'**
  String get columnIdentifier;

  /// No description provided for @columnStatus.
  ///
  /// In ja, this message translates to:
  /// **'状態'**
  String get columnStatus;

  /// No description provided for @columnReason.
  ///
  /// In ja, this message translates to:
  /// **'理由'**
  String get columnReason;

  /// No description provided for @columnSyntaxErrors.
  ///
  /// In ja, this message translates to:
  /// **'構文エラー'**
  String get columnSyntaxErrors;

  /// No description provided for @syntaxErrorsYes.
  ///
  /// In ja, this message translates to:
  /// **'あり'**
  String get syntaxErrorsYes;

  /// No description provided for @columnLibrary.
  ///
  /// In ja, this message translates to:
  /// **'ライブラリ'**
  String get columnLibrary;

  /// No description provided for @columnRole.
  ///
  /// In ja, this message translates to:
  /// **'区分'**
  String get columnRole;

  /// No description provided for @columnScope.
  ///
  /// In ja, this message translates to:
  /// **'スコープ'**
  String get columnScope;

  /// No description provided for @columnVersion.
  ///
  /// In ja, this message translates to:
  /// **'バージョン'**
  String get columnVersion;

  /// No description provided for @columnVersionStatus.
  ///
  /// In ja, this message translates to:
  /// **'バージョンの記載'**
  String get columnVersionStatus;

  /// No description provided for @columnBuildSystem.
  ///
  /// In ja, this message translates to:
  /// **'ビルドシステム'**
  String get columnBuildSystem;

  /// No description provided for @columnManifest.
  ///
  /// In ja, this message translates to:
  /// **'宣言元'**
  String get columnManifest;

  /// No description provided for @columnPlatform.
  ///
  /// In ja, this message translates to:
  /// **'プラットフォーム'**
  String get columnPlatform;

  /// No description provided for @columnKind.
  ///
  /// In ja, this message translates to:
  /// **'種類'**
  String get columnKind;

  /// No description provided for @columnCategory.
  ///
  /// In ja, this message translates to:
  /// **'分類'**
  String get columnCategory;

  /// No description provided for @columnName.
  ///
  /// In ja, this message translates to:
  /// **'名前'**
  String get columnName;

  /// No description provided for @columnEvidence.
  ///
  /// In ja, this message translates to:
  /// **'検出箇所数'**
  String get columnEvidence;

  /// No description provided for @columnOccurrences.
  ///
  /// In ja, this message translates to:
  /// **'出現回数'**
  String get columnOccurrences;

  /// No description provided for @columnSecretKind.
  ///
  /// In ja, this message translates to:
  /// **'種類'**
  String get columnSecretKind;

  /// No description provided for @valueNotInReport.
  ///
  /// In ja, this message translates to:
  /// **'（レポートに含まれません）'**
  String get valueNotInReport;

  /// No description provided for @versionRange.
  ///
  /// In ja, this message translates to:
  /// **'{min} ～ {max}'**
  String versionRange(String min, String max);

  /// No description provided for @versionRangeOpen.
  ///
  /// In ja, this message translates to:
  /// **'{min} 以上'**
  String versionRangeOpen(String min);

  /// No description provided for @versionRangeMaxOnly.
  ///
  /// In ja, this message translates to:
  /// **'{max} まで'**
  String versionRangeMaxOnly(String max);

  /// No description provided for @versionMaxInclusive.
  ///
  /// In ja, this message translates to:
  /// **'（上限を含む）'**
  String get versionMaxInclusive;

  /// No description provided for @coverageTableTitle.
  ///
  /// In ja, this message translates to:
  /// **'ファイルごとの記録'**
  String get coverageTableTitle;

  /// No description provided for @coverageTableNote.
  ///
  /// In ja, this message translates to:
  /// **'表の値は、レポートに記載された状態と理由の名前のままです。理由の意味は、サマリーの「読み取らなかったファイル」で説明しています。'**
  String get coverageTableNote;

  /// No description provided for @coverageAggregateExplanation.
  ///
  /// In ja, this message translates to:
  /// **'プライバシー設定が aggregate のため、ファイルごとの記録はレポートに含まれません。ファイル総数は {total}件です。内訳の件数は、サマリーで確認できます。'**
  String coverageAggregateExplanation(int total);

  /// No description provided for @coverageEmpty.
  ///
  /// In ja, this message translates to:
  /// **'ファイルの記録はありません。'**
  String get coverageEmpty;

  /// No description provided for @dependenciesTableTitle.
  ///
  /// In ja, this message translates to:
  /// **'依存ライブラリ'**
  String get dependenciesTableTitle;

  /// No description provided for @dependenciesTableNote.
  ///
  /// In ja, this message translates to:
  /// **'ビルドファイルに書かれた宣言の一覧です。実際にインストールされるバージョンは、ここには表示されません。'**
  String get dependenciesTableNote;

  /// No description provided for @dependenciesIdentifierNote.
  ///
  /// In ja, this message translates to:
  /// **'公開されているライブラリは名前で、それ以外は識別子（ハッシュ）で表示します。'**
  String get dependenciesIdentifierNote;

  /// No description provided for @dependenciesAggregateExplanation.
  ///
  /// In ja, this message translates to:
  /// **'プライバシー設定が aggregate のため、宣言元と、公開ライブラリ以外の名前や識別子は、レポートに含まれません。一覧には公開ライブラリの宣言のみが載り、それ以外の宣言は件数だけが記録されています。'**
  String get dependenciesAggregateExplanation;

  /// No description provided for @dependenciesVisibilityTitle.
  ///
  /// In ja, this message translates to:
  /// **'宣言の内訳（一覧に載らないものを含む）'**
  String get dependenciesVisibilityTitle;

  /// No description provided for @visibilityPublic.
  ///
  /// In ja, this message translates to:
  /// **'公開ライブラリ'**
  String get visibilityPublic;

  /// No description provided for @visibilityDeclaredInScan.
  ///
  /// In ja, this message translates to:
  /// **'スキャン内で宣言されたもの'**
  String get visibilityDeclaredInScan;

  /// No description provided for @visibilityNotPublic.
  ///
  /// In ja, this message translates to:
  /// **'公開されていないもの'**
  String get visibilityNotPublic;

  /// No description provided for @dependenciesEmpty.
  ///
  /// In ja, this message translates to:
  /// **'依存ライブラリの宣言はありません。'**
  String get dependenciesEmpty;

  /// No description provided for @runtimesTableTitle.
  ///
  /// In ja, this message translates to:
  /// **'ランタイム'**
  String get runtimesTableTitle;

  /// No description provided for @runtimesTableNote.
  ///
  /// In ja, this message translates to:
  /// **'ビルドファイルが指定する言語やランタイムのバージョンです。'**
  String get runtimesTableNote;

  /// No description provided for @runtimesAggregateExplanation.
  ///
  /// In ja, this message translates to:
  /// **'プライバシー設定が aggregate のため、宣言元はレポートに含まれません。'**
  String get runtimesAggregateExplanation;

  /// No description provided for @runtimesEmpty.
  ///
  /// In ja, this message translates to:
  /// **'ビルドファイルに宣言されたランタイムはありません。'**
  String get runtimesEmpty;

  /// No description provided for @touchpointsTableTitle.
  ///
  /// In ja, this message translates to:
  /// **'外部との接続'**
  String get touchpointsTableTitle;

  /// No description provided for @touchpointsTableNote.
  ///
  /// In ja, this message translates to:
  /// **'データベース、メッセージキュー、HTTPクライアント、クラウドSDK、設定キーなどへの参照を、ソースコードと設定ファイルから数えた結果です。検出のない項目は表示しません。接続先のアドレスや実際の通信は、レポートに含まれません。'**
  String get touchpointsTableNote;

  /// No description provided for @touchpointsEmpty.
  ///
  /// In ja, this message translates to:
  /// **'外部との接続は検出されませんでした。'**
  String get touchpointsEmpty;

  /// No description provided for @secretsTitle.
  ///
  /// In ja, this message translates to:
  /// **'シークレット（機密情報）の検出件数'**
  String get secretsTitle;

  /// No description provided for @secretsNote.
  ///
  /// In ja, this message translates to:
  /// **'検出した値、その一部、場所は、レポートにもこの画面にも含まれません。件数のみを表示します。'**
  String get secretsNote;

  /// No description provided for @secretsFilesScanned.
  ///
  /// In ja, this message translates to:
  /// **'調べたファイル'**
  String get secretsFilesScanned;

  /// No description provided for @secretsFilesWith.
  ///
  /// In ja, this message translates to:
  /// **'シークレットとみられる文字列を含むファイル'**
  String get secretsFilesWith;

  /// No description provided for @secretsTotal.
  ///
  /// In ja, this message translates to:
  /// **'検出の合計'**
  String get secretsTotal;

  /// No description provided for @secretsNone.
  ///
  /// In ja, this message translates to:
  /// **'検出件数は0件です。'**
  String get secretsNone;

  /// No description provided for @limitsTitle.
  ///
  /// In ja, this message translates to:
  /// **'静的解析の限界'**
  String get limitsTitle;

  /// No description provided for @limitsBody.
  ///
  /// In ja, this message translates to:
  /// **'このレポートは、ソースコードとビルド設定を、実行せずに読み取った結果です。件数は、見つかった記述の数です。脆弱性、コンプライアンス、安全性、コスト、リスクを評価したものではありません。動的に組み立てられる値、実行時の設定、ビルド後に決まる依存関係は反映されません。件数が0でも、存在しないことの証明にはなりません。'**
  String get limitsBody;

  /// No description provided for @otherSectionsTitle.
  ///
  /// In ja, this message translates to:
  /// **'このほかの項目'**
  String get otherSectionsTitle;

  /// No description provided for @otherSectionsBody.
  ///
  /// In ja, this message translates to:
  /// **'コードの構造やメトリクスなど、ここに表示していない項目は、HTMLレポートで確認できます。JSONとHTMLは同じ出力フォルダーに保存され、このアプリが書き換えることはありません。'**
  String get otherSectionsBody;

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

  /// No description provided for @dropTitle.
  ///
  /// In ja, this message translates to:
  /// **'フォルダーをここにドロップ'**
  String get dropTitle;

  /// No description provided for @dropOr.
  ///
  /// In ja, this message translates to:
  /// **'または'**
  String get dropOr;

  /// No description provided for @namesLabel.
  ///
  /// In ja, this message translates to:
  /// **'名前'**
  String get namesLabel;

  /// No description provided for @levelHashed.
  ///
  /// In ja, this message translates to:
  /// **'ハッシュ化'**
  String get levelHashed;

  /// No description provided for @levelAggregate.
  ///
  /// In ja, this message translates to:
  /// **'集計のみ'**
  String get levelAggregate;

  /// No description provided for @levelPlain.
  ///
  /// In ja, this message translates to:
  /// **'そのまま'**
  String get levelPlain;

  /// No description provided for @levelHashedHint.
  ///
  /// In ja, this message translates to:
  /// **'名前を符号に置き換えます（おすすめ）'**
  String get levelHashedHint;

  /// No description provided for @levelAggregateHint.
  ///
  /// In ja, this message translates to:
  /// **'名前の一覧を入れません'**
  String get levelAggregateHint;

  /// No description provided for @levelPlainHint.
  ///
  /// In ja, this message translates to:
  /// **'実際の名前が入ります'**
  String get levelPlainHint;

  /// No description provided for @aboutNames.
  ///
  /// In ja, this message translates to:
  /// **'名前の扱いについて'**
  String get aboutNames;

  /// No description provided for @aboutOutput.
  ///
  /// In ja, this message translates to:
  /// **'保存先について'**
  String get aboutOutput;

  /// No description provided for @changeShort.
  ///
  /// In ja, this message translates to:
  /// **'変更'**
  String get changeShort;

  /// No description provided for @closeDialog.
  ///
  /// In ja, this message translates to:
  /// **'閉じる'**
  String get closeDialog;

  /// No description provided for @doneTitle.
  ///
  /// In ja, this message translates to:
  /// **'分析が完了しました'**
  String get doneTitle;

  /// No description provided for @statFiles.
  ///
  /// In ja, this message translates to:
  /// **'ファイル'**
  String get statFiles;

  /// No description provided for @statLines.
  ///
  /// In ja, this message translates to:
  /// **'行のコード'**
  String get statLines;

  /// No description provided for @statLanguages.
  ///
  /// In ja, this message translates to:
  /// **'言語'**
  String get statLanguages;

  /// No description provided for @moreLanguages.
  ///
  /// In ja, this message translates to:
  /// **'ほか{count}言語'**
  String moreLanguages(int count);

  /// No description provided for @linesShort.
  ///
  /// In ja, this message translates to:
  /// **'{count}行'**
  String linesShort(int count);

  /// No description provided for @partialShort.
  ///
  /// In ja, this message translates to:
  /// **'一部のファイルを読み取れませんでした'**
  String get partialShort;

  /// No description provided for @showDetails.
  ///
  /// In ja, this message translates to:
  /// **'詳細'**
  String get showDetails;

  /// No description provided for @newScan.
  ///
  /// In ja, this message translates to:
  /// **'新しい分析'**
  String get newScan;

  /// No description provided for @backToSetup.
  ///
  /// In ja, this message translates to:
  /// **'戻る'**
  String get backToSetup;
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
      <String>['en', 'ja'].contains(locale.languageCode);

  @override
  bool shouldReload(_AppLocalizationsDelegate old) => false;
}

AppLocalizations lookupAppLocalizations(Locale locale) {
  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en':
      return AppLocalizationsEn();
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
