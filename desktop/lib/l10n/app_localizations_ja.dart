// ignore: unused_import
import 'package:intl/intl.dart' as intl;

import 'app_localizations.dart';

// ignore_for_file: type=lint

/// The translations for Japanese (`ja`).
class AppLocalizationsJa extends AppLocalizations {
  AppLocalizationsJa([String locale = 'ja']) : super(locale);

  @override
  String get appTitle => 'コードセンサス';

  @override
  String get chooseFolder => '分析するフォルダーを選択';

  @override
  String get startScan => '分析を開始';

  @override
  String get scanning => '分析中';

  @override
  String get scanResult => '分析結果';

  @override
  String get noFolderSelected => 'フォルダーが選択されていません。';

  @override
  String get selectedFolder => '選択したフォルダー';

  @override
  String get localOnlyNotice => '分析はこのパソコン内で行います。結果は自動送信されません。';

  @override
  String get scanFailed => '分析できませんでした。もう一度お試しください。';

  @override
  String get collectorVersion => 'スキャナーのバージョン';

  @override
  String get schemaVersion => 'レポート形式のバージョン';

  @override
  String get privacyLevel => 'プライバシー設定';

  @override
  String get filesTotal => 'ファイル総数';

  @override
  String get inventoryFiles => '集計したファイル数';

  @override
  String get inventoryCode => 'コードの行数';

  @override
  String get inventoryComments => 'コメントの行数';

  @override
  String get inventoryBlanks => '空白の行数';
}
