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
  String get languageSwitchLabel => '表示言語';

  @override
  String get chooseFolder => 'フォルダーを選ぶ';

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
  String get localOnlyNotice => 'このパソコンの中だけで分析します';

  @override
  String get folderHeading => '分析するフォルダーを選ぶ';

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
  String get privacyHeading => 'レポートに入る内容を確かめる';

  @override
  String get privacyContents =>
      'レポートに入るのは、ファイル数、言語ごとの行数、関数の長さや複雑さなどの数値と、使用しているライブラリの情報です。ソースコードの本文は入りません。コミットメッセージと、作成者の名前とメールアドレスも、どの設定でも入りません。';

  @override
  String get privacyHashedLead =>
      'ファイル名、フォルダー名、クラス名、関数名、社内ライブラリの名前、分析したフォルダーの名前は「ハッシュ化」されます。元の名前に戻せない16桁の英数字の符号に置き換えるため、レポートを見ても元の名前は分かりません。符号は分析のたびに変わります。';

  @override
  String get privacyHashedLinkable =>
      'ただし、同じレポートの中では、同じ名前に同じ符号が付きます。繰り返し出てくる符号は同じファイルや同じライブラリだと分かるため、互いに結び付けて読めます。';

  @override
  String get privacyHashedClear =>
      '次のものは、ハッシュ化されずにそのまま入ります。公開されている一般的なライブラリの名前（例: jackson-databind）と、バージョン番号です。バージョン番号には、このプロジェクト自身のもの（例: 1.4.0-SNAPSHOT）と、社内ライブラリのものも含まれます。';

  @override
  String get privacyAggregateLead =>
      'ファイル、フォルダー、クラス、関数、社内ライブラリなど、名前のあるものの一覧は、レポートに入りません。入るのは、合計や分布などの集計値だけです。';

  @override
  String get privacyAggregateClear =>
      '例外として、公開されている一般的なライブラリの名前（例: jackson-databind）と、そのバージョン番号は、そのまま入ります。社内ライブラリは、件数だけが入ります。';

  @override
  String get privacyPlainLead =>
      '分析したフォルダーからの相対パス、分析したフォルダー自身の名前、ファイル名、フォルダー名、クラス名、関数名、パッケージ名、社内ライブラリの名前とバージョン番号が、そのまま入ります。レポートを受け取った人は、これらを読めます。';

  @override
  String get privacyPlainAuthors => '作成者（コミットした人）の名前とメールアドレスは、平文でも入りません。';

  @override
  String get privacyExampleAggregate => 'ファイルの一覧は入りません（ファイル数などの合計だけが入ります）';

  @override
  String privacyCurrent(String level) {
    return '次の分析の設定: $level';
  }

  @override
  String get privacyNameAggregate => '集計のみ（aggregate）';

  @override
  String get privacyNameHashed => 'ハッシュ化（hashed）';

  @override
  String get privacyNamePlain => '平文（plain）';

  @override
  String get advancedSettingsTitle => '名前の扱いを変える（集計のみ／平文）';

  @override
  String get advancedSettingsSubtitle => '通常は変更する必要はありません。ここでレポートの名前の扱いを選べます。';

  @override
  String get privacyOptionAggregate => '名前の一覧を入れず、集計値だけを入れます。';

  @override
  String get privacyOptionHashed => '名前を符号に置き換えます。標準の設定です。';

  @override
  String get privacyOptionPlain => '実際の名前をそのまま入れます。分析のたびに確認します。';

  @override
  String get privacyNotSaved => 'この設定は保存されません。分析を始めるたびに、ハッシュ化に戻ります。';

  @override
  String get plainConfirmTitle => '平文で分析しますか？';

  @override
  String get plainConfirmBody =>
      'レポートに、実際のファイルパス、フォルダー名、ファイル名、クラス名、関数名、社内ライブラリの名前などがそのまま入ります。レポートを受け取った人は、これらを読めます。作成者の名前とメールアドレス、ソースコードの本文は入りません。';

  @override
  String get plainConfirmAsk => 'この分析を平文で行いますか？ 次の分析では、改めて確認します。';

  @override
  String get plainConfirmCancel => 'キャンセル';

  @override
  String get plainConfirmOk => '平文で分析する';

  @override
  String get privacyExampleTitle => '例（架空のファイルです）';

  @override
  String get privacyExampleOriginal => '元のパス';

  @override
  String get privacyExampleReport => 'レポートでの表記';

  @override
  String get privacyExamplePath => '顧客資料/案件A/請求書発行.java';

  @override
  String get figureHashed => '図1　名前はハッシュに置き換わります（架空のファイルの例）';

  @override
  String get figureAggregate => '図1　名前の一覧は入りません（架空のファイルの例）';

  @override
  String get figurePlain => '図1　名前はそのまま入ります（架空のファイルの例）';

  @override
  String get legendReplaced => '置き換え';

  @override
  String get legendKept => 'そのまま';

  @override
  String get legendOmitted => '入らない';

  @override
  String get legendNames => 'ファイル・フォルダー・クラス・関数・社内ライブラリの名前';

  @override
  String get legendPublic => '公開ライブラリの名前とバージョン番号';

  @override
  String get legendAuthors => '作成者の名前とメールアドレス';

  @override
  String get changeFolder => '変更';

  @override
  String get changeFolderLabel => '分析するフォルダーを変更';

  @override
  String get outputAboutFiles => '保存したファイルについて';

  @override
  String get outputHeading => '保存先を確かめて開始する';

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
  String get osMemoryMac =>
      'ただし、macOSのフォルダー選択画面の「フォルダへ移動」（Command+Shift+G）に入力した場所は、macOS自身がFinderの設定に履歴として残します。この履歴はこのアプリの外にあり、このアプリは消しません。';

  @override
  String get osMemoryWindows =>
      'ただし、Windowsのフォルダー選択画面は、最後に開いた場所をWindows自身がユーザーの設定（レジストリ）に残すことがあります。この記録はこのアプリの外にあり、このアプリは消しません。';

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
  String get scanCancelled => '分析を中止しました';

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
  String get skipGitignoredLabel => '.gitignore で除外';

  @override
  String get skipGitignoredExplanation =>
      '.gitignore で除外されたファイル(ビルド成果物や node_modules など)のため、内容を読み取りませんでした。';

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
  String get viewSummary => 'サマリー';

  @override
  String get viewDetails => '詳細';

  @override
  String get detailsTitle => '詳細（情報システム・情報セキュリティ担当者向け）';

  @override
  String get detailsIntro =>
      'このスキャンが収集した内容と、レポートに含まれる識別子を確認できます。値はレポートの記載のままです。このアプリは、件数から得点や判定を作りません。';

  @override
  String get detailsLoading => 'レポートを読み込んでいます';

  @override
  String get detailsLoadFailed =>
      'レポートを読み込めませんでした。出力フォルダーの codecensus-report.json を確認してください。';

  @override
  String get metaTitle => 'スキャンの情報';

  @override
  String get metaScanTime => 'スキャン日時（UTC）';

  @override
  String get metaHost => 'スキャンを実行したOS';

  @override
  String get metaDuration => '所要時間';

  @override
  String durationMs(int ms) {
    final intl.NumberFormat msNumberFormat = intl.NumberFormat.decimalPattern(
      localeName,
    );
    final String msString = msNumberFormat.format(ms);

    return '$msStringミリ秒';
  }

  @override
  String get metaSettings => 'スキャンの設定';

  @override
  String get metaRootCount => 'スキャン対象のフォルダー数';

  @override
  String get metaMaxFileSize => 'ファイルサイズの上限（超えると内容を読み取りません）';

  @override
  String byteCount(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countStringバイト';
  }

  @override
  String get privacyAggregateDescription =>
      '集計のみ（aggregate）: ファイル、フォルダー、クラス、関数、社内ライブラリの名前は、レポートに含まれません。公開されている一般的なライブラリの名前と、バージョン番号は、そのまま記録されます。';

  @override
  String get privacyHashedDescription =>
      'ハッシュ化（hashed）: ファイルのパスや名前などは、ハッシュ値で記録されます。公開されている一般的なライブラリの名前と、バージョン番号は、そのまま記録されます。';

  @override
  String get privacyPlainDescription =>
      '平文（plain）: スキャン対象のフォルダーからの相対パスと、実際の名前が、そのまま記録されます。作成者の名前とメールアドレスは記録されません。';

  @override
  String get tableSearchHint => '表示中の項目から検索';

  @override
  String tableRowCount(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countString件';
  }

  @override
  String tableRowsShown(int shown, int total) {
    final intl.NumberFormat shownNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String shownString = shownNumberFormat.format(shown);
    final intl.NumberFormat totalNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String totalString = totalNumberFormat.format(total);

    return '$shownString / $totalString件';
  }

  @override
  String get tableNoMatch => '検索に一致する行はありません。';

  @override
  String tableGridLabel(String title) {
    return '$title（上下左右の矢印キーでスクロール）';
  }

  @override
  String get tableEmptyCell => '—';

  @override
  String get columnIdentifier => '識別子';

  @override
  String get columnStatus => '状態';

  @override
  String get columnReason => '理由';

  @override
  String get columnSyntaxErrors => '構文エラー';

  @override
  String get syntaxErrorsYes => 'あり';

  @override
  String get columnLibrary => 'ライブラリ';

  @override
  String get columnRole => '区分';

  @override
  String get columnScope => 'スコープ';

  @override
  String get columnVersion => 'バージョン';

  @override
  String get columnVersionStatus => 'バージョンの記載';

  @override
  String get columnBuildSystem => 'ビルドシステム';

  @override
  String get columnManifest => '宣言元';

  @override
  String get columnPlatform => 'プラットフォーム';

  @override
  String get columnKind => '種類';

  @override
  String get columnCategory => '分類';

  @override
  String get columnName => '名前';

  @override
  String get columnEvidence => '検出箇所数';

  @override
  String get columnOccurrences => '出現回数';

  @override
  String get columnSecretKind => '種類';

  @override
  String get valueNotInReport => '（レポートに含まれません）';

  @override
  String versionRange(String min, String max) {
    return '$min ～ $max';
  }

  @override
  String versionRangeOpen(String min) {
    return '$min 以上';
  }

  @override
  String versionRangeMaxOnly(String max) {
    return '$max まで';
  }

  @override
  String get versionMaxInclusive => '（上限を含む）';

  @override
  String get coverageTableTitle => 'ファイルごとの記録';

  @override
  String get coverageTableNote =>
      '表の値は、レポートに記載された状態と理由の名前のままです。理由の意味は、サマリーの「読み取らなかったファイル」で説明しています。';

  @override
  String coverageAggregateExplanation(int total) {
    final intl.NumberFormat totalNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String totalString = totalNumberFormat.format(total);

    return 'プライバシー設定が aggregate のため、ファイルごとの記録はレポートに含まれません。ファイル総数は $totalString件です。内訳の件数は、サマリーで確認できます。';
  }

  @override
  String get coverageEmpty => 'ファイルの記録はありません。';

  @override
  String get dependenciesTableTitle => '依存ライブラリ';

  @override
  String get dependenciesTableNote =>
      'ビルドファイルに書かれた宣言の一覧です。実際にインストールされるバージョンは、ここには表示されません。';

  @override
  String get dependenciesIdentifierNote =>
      '公開されているライブラリは名前で、それ以外は識別子（ハッシュ）で表示します。';

  @override
  String get dependenciesAggregateExplanation =>
      'プライバシー設定が aggregate のため、宣言元と、公開ライブラリ以外の名前や識別子は、レポートに含まれません。一覧には公開ライブラリの宣言のみが載り、それ以外の宣言は件数だけが記録されています。';

  @override
  String get dependenciesVisibilityTitle => '宣言の内訳（一覧に載らないものを含む）';

  @override
  String get visibilityPublic => '公開ライブラリ';

  @override
  String get visibilityDeclaredInScan => 'スキャン内で宣言されたもの';

  @override
  String get visibilityNotPublic => '公開されていないもの';

  @override
  String get dependenciesEmpty => '依存ライブラリの宣言はありません。';

  @override
  String get runtimesTableTitle => 'ランタイム';

  @override
  String get runtimesTableNote => 'ビルドファイルが指定する言語やランタイムのバージョンです。';

  @override
  String get runtimesAggregateExplanation =>
      'プライバシー設定が aggregate のため、宣言元はレポートに含まれません。';

  @override
  String get runtimesEmpty => 'ビルドファイルに宣言されたランタイムはありません。';

  @override
  String get touchpointsTableTitle => '外部との接続';

  @override
  String get touchpointsTableNote =>
      'データベース、メッセージキュー、HTTPクライアント、クラウドSDK、設定キーなどへの参照を、ソースコードと設定ファイルから数えた結果です。検出のない項目は表示しません。接続先のアドレスや実際の通信は、レポートに含まれません。';

  @override
  String get touchpointsEmpty => '外部との接続は検出されませんでした。';

  @override
  String get secretsTitle => 'シークレット（機密情報）の検出件数';

  @override
  String get secretsNote => '検出した値、その一部、場所は、レポートにもこの画面にも含まれません。件数のみを表示します。';

  @override
  String get secretsFilesScanned => '調べたファイル';

  @override
  String get secretsFilesWith => 'シークレットとみられる文字列を含むファイル';

  @override
  String get secretsTotal => '検出の合計';

  @override
  String get secretsNone => '検出件数は0件です。';

  @override
  String get limitsTitle => '静的解析の限界';

  @override
  String get limitsBody =>
      'このレポートは、ソースコードとビルド設定を、実行せずに読み取った結果です。件数は、見つかった記述の数です。脆弱性、コンプライアンス、安全性、コスト、リスクを評価したものではありません。動的に組み立てられる値、実行時の設定、ビルド後に決まる依存関係は反映されません。件数が0でも、存在しないことの証明にはなりません。';

  @override
  String get otherSectionsTitle => 'このほかの項目';

  @override
  String get otherSectionsBody =>
      'コードの構造やメトリクスなど、ここに表示していない項目は、HTMLレポートで確認できます。JSONとHTMLは同じ出力フォルダーに保存され、このアプリが書き換えることはありません。';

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

  @override
  String get dropTitle => 'フォルダーをここにドロップ';

  @override
  String get dropOr => 'または';

  @override
  String get namesLabel => '名前';

  @override
  String get levelHashed => 'ハッシュ化';

  @override
  String get levelAggregate => '集計のみ';

  @override
  String get levelPlain => 'そのまま';

  @override
  String get levelHashedHint => '名前を符号に置き換えます（おすすめ）';

  @override
  String get levelAggregateHint => '名前の一覧を入れません';

  @override
  String get levelPlainHint => '実際の名前が入ります';

  @override
  String get aboutNames => '名前の扱いについて';

  @override
  String get aboutOutput => '保存先について';

  @override
  String get changeShort => '変更';

  @override
  String get closeDialog => '閉じる';

  @override
  String get doneTitle => '分析が完了しました';

  @override
  String get statFiles => 'ファイル';

  @override
  String get statLines => '行のコード';

  @override
  String get statLanguages => '言語';

  @override
  String moreLanguages(int count) {
    return 'ほか$count言語';
  }

  @override
  String linesShort(int count) {
    final intl.NumberFormat countNumberFormat =
        intl.NumberFormat.decimalPattern(localeName);
    final String countString = countNumberFormat.format(count);

    return '$countString行';
  }

  @override
  String get partialShort => '一部のファイルを読み取れませんでした';

  @override
  String get showDetails => '詳細';

  @override
  String get newScan => '新しい分析';

  @override
  String get backToSetup => '戻る';
}
