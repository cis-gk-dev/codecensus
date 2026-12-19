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
  String get folderHeading => '分析するフォルダー';

  @override
  String get dropHint => 'ここにフォルダーをドロップするか、下のボタンで選択してください。1回に分析できるフォルダーは1つです。';

  @override
  String get dropActive => 'ドロップして選択';

  @override
  String get changeFolderHint => '別のフォルダーをドロップするか、ボタンで選び直すと、選択を変更できます。';

  @override
  String get dropRefusedNotAFolder => 'ファイルは分析できません。フォルダーを1つドロップしてください。';

  @override
  String get dropRefusedSeveral => '複数の項目は同時に分析できません。1回に分析できるフォルダーは1つです。';

  @override
  String get privacyHeading => 'レポートに含める情報';

  @override
  String get privacyContents =>
      'レポートに入るのは、ファイル数、言語ごとの行数、関数の長さや複雑さなどの数値です。ソースコードの本文は入りません。';

  @override
  String get privacyHashedLead =>
      'ファイル名やフォルダー名などの名前は「ハッシュ化」されます。元の名前に戻せない英数字の符号に置き換えるため、レポートを見ても元の名前は分かりません。符号は分析のたびに変わります。';

  @override
  String get privacyExampleTitle => '例（架空のファイルです）';

  @override
  String get privacyExampleOriginal => '元のパス';

  @override
  String get privacyExampleReport => 'レポートでの表記';

  @override
  String get outputHeading => 'レポートの保存先';

  @override
  String get outputLocation => '保存先';

  @override
  String get changeOutput => '保存先を変更';

  @override
  String get outputNewFolder => '分析のたびに、この保存先の中に新しいフォルダーが作られます。前回の結果は上書きされません。';

  @override
  String get outputRemains =>
      'アプリを閉じたあとも、保存先のフォルダーとその中のレポートファイル2つ（codecensus-report.html と codecensus-report.json）が残ります。このアプリは、選んだフォルダーの場所を記録せず、保存先のフォルダーも自動では削除しません。不要になったら、フォルダーごと削除してください。';

  @override
  String get problemInputMissing =>
      '選んだフォルダーが見つかりません。移動または削除された可能性があります。別のフォルダーを選択してください。';

  @override
  String get problemInputNotFolder => '選んだ項目はフォルダーではありません。フォルダーを選択してください。';

  @override
  String get problemInputUnreadable =>
      '選んだフォルダーを読み取れません。アクセス権限を確認するか、別のフォルダーを選択してください。';

  @override
  String get problemOutputInsideInput =>
      '保存先が、分析するフォルダーの中にあります。レポートが分析の対象に混ざらないよう、保存先を分析するフォルダーの外に変更してください。';

  @override
  String get problemOutputNotWritable => '保存先に書き込めません。書き込める保存先を選択してください。';

  @override
  String get cancelScan => '分析を中止';

  @override
  String get cancelling => '中止しています';

  @override
  String get scanCancelled => '分析を中止しました。もう一度分析を開始できます。';

  @override
  String scanProgress(int done, int total) {
    final intl.NumberFormat doneNumberFormat = intl.NumberFormat.decimalPattern(
      localeName,
    );
    final String doneString = doneNumberFormat.format(done);
    final intl.NumberFormat totalNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String totalString = totalNumberFormat.format(total);

    return '$doneString / $totalString ファイル';
  }

  @override
  String get scannerUnavailableTitle => '分析用のスキャナーを起動できません';

  @override
  String get scannerUnavailableBody =>
      'このアプリに同梱されているスキャナーが見つからないか、アプリとバージョンが一致しません。アプリを再インストールしてください。';

  @override
  String get collectorVersion => 'スキャナーのバージョン';

  @override
  String get schemaVersion => 'レポート形式のバージョン';

  @override
  String get privacyLevel => 'プライバシー設定';

  @override
  String get filesTotal => 'ファイル総数';

  @override
  String fileCount(int count) {
    return '$count件';
  }

  @override
  String get analysisSectionTitle => '分析したファイル';

  @override
  String get analysisParsed => '詳細に分析したファイル';

  @override
  String get analysisCountedOnly => '行数などの集計のみのファイル';

  @override
  String get analysisCountedOnlyNote =>
      '集計のみのファイルは、ファイル数と行数は数えましたが、内容の詳細な分析は行っていません。';

  @override
  String get languagesSectionTitle => '言語別のファイル数';

  @override
  String get firstPartyTitle => 'アプリケーションのコード';

  @override
  String get firstPartyNote => 'このフォルダーのために書かれたコードです。自動生成ファイルと外部ライブラリは含みません。';

  @override
  String get generatedTitle => '自動生成されたファイル';

  @override
  String get generatedNote => 'ツールが生成したファイルです。アプリケーションのコードとは別に数えています。';

  @override
  String get vendoredTitle => '外部ライブラリ（サードパーティ）';

  @override
  String get vendoredNote =>
      'node_modules や vendor など、外部から取り込まれたコードです。アプリケーションのコードとは別に数えています。';

  @override
  String get columnLanguage => '言語';

  @override
  String get columnFiles => 'ファイル数';

  @override
  String get columnCode => 'コード';

  @override
  String get columnComments => 'コメント';

  @override
  String get columnBlanks => '空白';

  @override
  String get totalRow => '合計';

  @override
  String get noLanguages => '言語を判別できたファイルはありません。';

  @override
  String get omissionsSectionTitle => '読み取らなかったファイル';

  @override
  String get skippedGroupTitle => '内容を読み取らなかったファイル';

  @override
  String get failedGroupTitle => '読み取りや分析に失敗したファイル';

  @override
  String get noOmissions => 'すべてのファイルを読み取りました。';

  @override
  String get unreadableDirectories => '読み取れなかったフォルダー';

  @override
  String get unreadableDirectoriesNote =>
      'アクセス権限などの理由で開けなかったフォルダーです。中のファイルは数えていません。';

  @override
  String folderCount(int count) {
    return '$count個';
  }

  @override
  String get reasonUnknownExplanation =>
      'この理由の説明は、このアプリには登録されていません。レポートの値をそのまま表示しています。';

  @override
  String get skipBinaryLabel => 'バイナリファイル';

  @override
  String get skipBinaryExplanation => '画像や実行ファイルなど、文字として読めないファイルです。数だけを記録しました。';

  @override
  String get skipOversizedLabel => 'サイズが大きいファイル';

  @override
  String get skipOversizedExplanation => '設定されたサイズの上限を超えているため、内容を読み取りませんでした。';

  @override
  String get skipMinifiedLabel => '圧縮されたコード';

  @override
  String get skipMinifiedExplanation => '改行や空白を省いて圧縮されたコードです。内容は読み取りませんでした。';

  @override
  String get skipSymlinkLabel => 'シンボリックリンク';

  @override
  String get skipSymlinkExplanation => '別の場所を指すショートカットです。たどらずに、記録のみ行いました。';

  @override
  String get skipSpecialLabel => '特殊なファイル';

  @override
  String get skipSpecialExplanation => 'ソケットやデバイスなど、通常のファイルではない項目です。';

  @override
  String get skipExcludedLabel => '除外設定により対象外';

  @override
  String get skipExcludedExplanation => '指定された条件で対象から外されたため、内容を読み取りませんでした。';

  @override
  String get failIoLabel => '読み取りに失敗';

  @override
  String get failIoExplanation => 'ファイルまたはフォルダーを読み取れませんでした。';

  @override
  String get failParseLabel => '解析に失敗';

  @override
  String get failParseExplanation => '内容を解析できませんでした。';

  @override
  String get failInternalLabel => '内部エラー';

  @override
  String get failInternalExplanation => '分析中に内部エラーが発生しました。';

  @override
  String get nextStepsTitle => 'レポートを確認';

  @override
  String get openReport => 'HTMLレポートを開く';

  @override
  String get openFolder => '出力フォルダーを開く';

  @override
  String get outputFolder => '出力フォルダー';

  @override
  String get openFailed => '開けませんでした。出力フォルダーを手動で開いてください。';

  @override
  String get sharingNotice =>
      'このアプリは、レポートをどこにも送信しません。レポートを共有する場合は、出力フォルダーのファイルを、ご自身の手で送ってください。';

  @override
  String get failureNextStepLabel => '次の操作';

  @override
  String get retryScan => 'もう一度分析する';

  @override
  String get resetSettings => '設定を初期状態に戻す';

  @override
  String get failureDetails => '詳細';

  @override
  String get failureDetailsNote => 'スキャナーが出力した内容です。フォルダー名などが含まれることがあります。';

  @override
  String failureExitCode(int code) {
    return '終了コード: $code';
  }

  @override
  String get failureScannerMissing => '分析用のスキャナーを起動できませんでした。';

  @override
  String get failureScannerMissingNext => 'アプリを再インストールしてください。';

  @override
  String get failureScanFailed => '分析に失敗しました。レポートは作成されていません。';

  @override
  String get failureScanFailedNext => '分析するフォルダーと出力先にアクセスできるか確認して、もう一度お試しください。';

  @override
  String get failureUsageRejected => 'スキャナーが分析の設定を受け付けませんでした。';

  @override
  String get failureUsageRejectedNext => '設定を初期状態に戻して、もう一度お試しください。';

  @override
  String get failureUnexpectedExit => 'スキャナーが途中で予期せず終了しました。レポートは作成されていません。';

  @override
  String get failureUnexpectedExitNext =>
      'もう一度お試しください。繰り返し起きる場合は、アプリを再起動してください。';

  @override
  String get failureReportMissing => '分析は終了しましたが、レポートのファイルが見つかりません。';

  @override
  String get failureReportMissingNext => 'もう一度分析してください。';

  @override
  String get failureReportUnreadable => 'レポートを読み取れませんでした。';

  @override
  String get failureReportUnreadableNext => 'ファイルが壊れている可能性があります。もう一度分析してください。';

  @override
  String get failureReportIncompatible => 'レポートの形式が、このアプリに対応していません。';

  @override
  String get failureReportIncompatibleNext =>
      'アプリとスキャナーのバージョンが一致していない可能性があります。アプリを再インストールしてください。';

  @override
  String get failurePrivacyMismatch =>
      'レポートのプライバシー設定が、指定した設定と一致しません。安全のため、結果は表示しません。';

  @override
  String get failurePrivacyMismatchNext =>
      'もう一度分析してください。解決しない場合は、アプリを再インストールしてください。';

  @override
  String get partialTitle => '一部のファイルを分析できませんでした';

  @override
  String get partialIntro => 'レポートは作成されました。分析できた範囲の結果を、以下で確認できます。';

  @override
  String partialUnreadableDirectories(int count) {
    return 'アクセス権限などの理由で開けなかったフォルダーが$count個あります。中のファイルは数えていません。';
  }

  @override
  String partialIncompleteFiles(int count) {
    return '読み取りに失敗した、またはサイズの上限を超えたファイルが$count件あります。';
  }

  @override
  String get partialUnknownReason => '理由は、下の「読み取らなかったファイル」で確認できます。';

  @override
  String get partialRecovery =>
      'フォルダーやファイルのアクセス権限を確認してから、もう一度分析すると、結果が増えることがあります。';

  @override
  String get completeExclusionsNote =>
      'バイナリや圧縮されたコードなど、読み取らない種類のファイルは、数だけを記録します。これは正常な動作です。';
}
