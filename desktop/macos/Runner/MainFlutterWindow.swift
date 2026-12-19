import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow {
  override func awakeFromNib() {
    let flutterViewController = FlutterViewController()
    let windowFrame = self.frame
    self.contentViewController = flutterViewController
    self.setFrame(windowFrame, display: true)

    RegisterGeneratedPlugins(registry: flutterViewController)

    // lib/panel_state.dart calls this after each folder panel closes.
    FlutterMethodChannel(
      name: "jp.codecensus.codecensusDesktop/panel_state",
      binaryMessenger: flutterViewController.engine.binaryMessenger
    ).setMethodCallHandler { call, result in
      if call.method == "clear" {
        PanelState.clear()
        result(nil)
      } else {
        result(FlutterMethodNotImplemented)
      }
    }

    // lib/app_language.dart calls this at launch and on every language switch.
    FlutterMethodChannel(
      name: "jp.codecensus.codecensusDesktop/menu_language",
      binaryMessenger: flutterViewController.engine.binaryMessenger
    ).setMethodCallHandler { [weak self] call, result in
      if call.method == "set", let language = call.arguments as? String,
        let menu = NSApp.mainMenu
      {
        MenuLanguage.apply(language, to: menu)
        if let name = MenuLanguage.appName[language] { self?.title = name }
        result(nil)
      } else if call.method == "titles", let menu = NSApp.mainMenu {
        result(MenuLanguage.titles(of: menu))
      } else {
        result(FlutterMethodNotImplemented)
      }
    }

    if let name = Bundle.main.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String {
      self.title = name
    }

    super.awakeFromNib()
  }
}
