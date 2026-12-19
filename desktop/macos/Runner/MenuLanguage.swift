import Cocoa

/// Puts the macOS menu bar's own items, and the window title, in the language the
/// app is showing.
///
/// `MainMenu.xib` holds one set of titles (English, with the Japanese app name),
/// and the in-app 日本語 / English switch changes the language at run time, so a
/// per-language xib would follow the system language instead. The menu follows
/// the app language: lib/app_language.dart calls this through a method channel at
/// launch and on every switch. The system-language alternative would show an
/// English menu over a Japanese window on an English Mac, which is the default
/// the app starts in.
///
/// What this cannot change: the bold app name in the menu bar comes from
/// `CFBundleName` and stays `コードセンサス` in both languages. Menu items the
/// system adds itself (Start Dictation, Emoji and Symbols, Writing Tools) and
/// the system panels follow the system language; `CFBundleLocalizations` in
/// Info.plist lists `ja` and `en` so they use one of the two.
enum MenuLanguage {
  /// The app name in each language, used wherever a title carries it.
  static let appName = ["ja": "コードセンサス", "en": "Codecensus"]

  /// The app name as the xib writes it. Titles that hold it are matched with
  /// the name replaced by `%@`.
  static let xibAppName = "コードセンサス"

  /// The xib's English titles and their Japanese text, in the wording macOS uses
  /// for the same items. `%@` stands for the app name.
  static let japanese: [String: String] = [
    "About %@": "%@について",
    "Preferences…": "設定…",
    // macOS 13 and later rename the xib's "Preferences…" to "Settings…" before
    // the app's first title is read, so that is the title this table meets.
    "Settings…": "設定…",
    "Services": "サービス",
    "Hide %@": "%@を隠す",
    "Hide Others": "ほかを隠す",
    "Show All": "すべてを表示",
    "Quit %@": "%@を終了",
    "Edit": "編集",
    "Undo": "取り消す",
    "Redo": "やり直す",
    "Cut": "カット",
    "Copy": "コピー",
    "Paste": "ペースト",
    "Paste and Match Style": "ペーストしてスタイルを合わせる",
    "Delete": "削除",
    "Select All": "すべてを選択",
    "Find": "検索",
    "Find…": "検索…",
    "Find and Replace…": "検索と置換…",
    "Find Next": "次を検索",
    "Find Previous": "前を検索",
    "Use Selection for Find": "選択部分を検索に使用",
    "Jump to Selection": "選択部分へジャンプ",
    "Spelling and Grammar": "スペルと文法",
    "Show Spelling and Grammar": "スペルと文法を表示",
    "Check Document Now": "今すぐ書類をチェック",
    "Check Spelling While Typing": "入力中にスペルをチェック",
    "Check Grammar With Spelling": "スペルと一緒に文法をチェック",
    "Correct Spelling Automatically": "スペルを自動修正",
    "Substitutions": "置換",
    "Show Substitutions": "置換を表示",
    "Smart Copy/Paste": "スマートコピー/ペースト",
    "Smart Quotes": "スマート引用符",
    "Smart Dashes": "スマートダッシュ",
    "Smart Links": "スマートリンク",
    "Data Detectors": "データ検出",
    "Text Replacement": "テキスト置換",
    "Transformations": "変換",
    "Make Upper Case": "大文字にする",
    "Make Lower Case": "小文字にする",
    "Capitalize": "先頭を大文字にする",
    "Speech": "スピーチ",
    "Start Speaking": "読み上げを開始",
    "Stop Speaking": "読み上げを停止",
    "View": "表示",
    "Enter Full Screen": "フルスクリーンにする",
    "Window": "ウインドウ",
    "Minimize": "しまう",
    "Zoom": "拡大/縮小",
    "Bring All to Front": "すべてを手前に移動",
    "Help": "ヘルプ",
  ]

  /// The title for the xib title [original] in [language] (`ja` or `en`), or
  /// nil when the table has no row for it (an item the system added).
  static func title(forXibTitle original: String, language: String) -> String? {
    let key = original.replacingOccurrences(of: xibAppName, with: "%@")
    guard let name = appName[language] else { return nil }
    if key == "%@" { return name }
    let text: String
    if language == "ja" {
      guard let ja = japanese[key] else { return nil }
      text = ja
    } else {
      text = key
    }
    return text.replacingOccurrences(of: "%@", with: name)
  }

  /// Titles as `MainMenu.xib` set them, kept the first time a menu is visited.
  private static var originals: [ObjectIdentifier: String] = [:]

  /// Sets every item and submenu title under [menu]. Main thread only.
  static func apply(_ language: String, to menu: NSMenu) {
    for item in menu.items where !item.isSeparatorItem {
      let id = ObjectIdentifier(item)
      let original = originals[id] ?? item.title
      originals[id] = original
      if let title = title(forXibTitle: original, language: language) {
        item.title = title
        item.submenu?.title = title
      }
      if let submenu = item.submenu {
        apply(language, to: submenu)
      }
    }
  }

  /// Every item title under [menu], depth first, separators left out. The
  /// integration test reads the running app's menu with this.
  static func titles(of menu: NSMenu) -> [String] {
    menu.items.flatMap { item -> [String] in
      item.isSeparatorItem ? [] : [item.title] + (item.submenu.map(titles(of:)) ?? [])
    }
  }
}
