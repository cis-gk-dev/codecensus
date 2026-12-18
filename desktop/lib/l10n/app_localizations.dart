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

  /// No description provided for @scanFailed.
  ///
  /// In ja, this message translates to:
  /// **'分析できませんでした。もう一度お試しください。'**
  String get scanFailed;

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

  /// No description provided for @inventoryFiles.
  ///
  /// In ja, this message translates to:
  /// **'集計したファイル数'**
  String get inventoryFiles;

  /// No description provided for @inventoryCode.
  ///
  /// In ja, this message translates to:
  /// **'コードの行数'**
  String get inventoryCode;

  /// No description provided for @inventoryComments.
  ///
  /// In ja, this message translates to:
  /// **'コメントの行数'**
  String get inventoryComments;

  /// No description provided for @inventoryBlanks.
  ///
  /// In ja, this message translates to:
  /// **'空白の行数'**
  String get inventoryBlanks;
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
