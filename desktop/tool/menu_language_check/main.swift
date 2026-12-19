import Cocoa

// Builds an NSMenu from the titles in macos/Runner/Base.lproj/MainMenu.xib,
// then runs MenuLanguage.apply (the code the app ships) on it. Fails when an
// item has no Japanese title, when English does not return the original
// wording with the English app name, or when a switch back and forth drifts.
// Built and run by tool/test_menu_language.sh.

func fail(_ message: String) -> Never {
  FileHandle.standardError.write(Data("FAIL: \(message)\n".utf8))
  exit(1)
}

final class XibMenu: NSObject, XMLParserDelegate {
  let root = NSMenu(title: "Main Menu")
  private var menus: [NSMenu] = []
  private var items: [NSMenuItem] = []

  func parser(
    _ parser: XMLParser, didStartElement name: String, namespaceURI: String?,
    qualifiedName: String?, attributes: [String: String]
  ) {
    switch name {
    case "menu":
      if menus.isEmpty {
        menus.append(root)
      } else {
        let menu = NSMenu(title: attributes["title"] ?? "")
        items.last?.submenu = menu
        menus.append(menu)
      }
    case "menuItem":
      let item =
        attributes["isSeparatorItem"] == "YES"
        ? NSMenuItem.separator()
        : NSMenuItem(title: attributes["title"] ?? "", action: nil, keyEquivalent: "")
      menus.last?.addItem(item)
      items.append(item)
    default:
      break
    }
  }

  func parser(
    _ parser: XMLParser, didEndElement name: String, namespaceURI: String?,
    qualifiedName: String?
  ) {
    if name == "menu" { menus.removeLast() }
    if name == "menuItem" { items.removeLast() }
  }
}

func titles(_ menu: NSMenu) -> [String] { MenuLanguage.titles(of: menu) }

guard CommandLine.arguments.count == 2,
  let parser = XMLParser(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1]))
else { fail("usage: check MainMenu.xib") }
let xib = XibMenu()
parser.delegate = xib
guard parser.parse() else { fail("cannot parse the xib") }

let original = titles(xib.root)
if original.count < 40 { fail("only \(original.count) menu titles read from the xib") }

MenuLanguage.apply("ja", to: xib.root)
let japanese = titles(xib.root)
for (before, after) in zip(original, japanese) {
  if MenuLanguage.title(forXibTitle: before, language: "ja") == nil {
    fail("no Japanese title for \"\(before)\"")
  }
  if before == after && before != "コードセンサス" { fail("\"\(before)\" was not translated") }
  if after.contains("%@") { fail("\"\(after)\" still holds a placeholder") }
}
if !japanese.contains("コードセンサスを終了") { fail("Quit item is not Japanese: \(japanese)") }
if !japanese.contains("コードセンサスについて") { fail("About item is not Japanese") }

MenuLanguage.apply("en", to: xib.root)
let english = titles(xib.root)
let expected = original.map { $0.replacingOccurrences(of: "コードセンサス", with: "Codecensus") }
if english != expected { fail("English titles differ: \(zip(english, expected).filter { $0 != $1 })") }
if !english.contains("Quit Codecensus") { fail("Quit item is not English") }

MenuLanguage.apply("ja", to: xib.root)
if titles(xib.root) != japanese { fail("ja, en, ja did not return the same titles") }

print("ok: \(original.count) menu titles localized")
