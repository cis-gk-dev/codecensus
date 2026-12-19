import Foundation

/// The system folder panel remembers the folder it last returned. When the
/// panel closes, AppKit writes a bookmark of that folder into the app's own
/// preferences (`NSOSPLastRootDirectory`), and the next panel opens there. The
/// app promises to keep no folder history (#64), so it removes these keys after
/// every panel, at launch (an older build may have left one) and at quit.
///
/// The keys named here are the ones AppKit has used for the panel's folder.
/// The panel's other keys (window sizes) hold no path.
enum PanelState {
  static let folderKeys = [
    "NSOSPLastRootDirectory",
    "NSNavLastRootDirectory",
    "NSNavLastCurrentDirectory",
  ]

  static func clear(_ defaults: UserDefaults = .standard) {
    for key in folderKeys {
      defaults.removeObject(forKey: key)
    }
  }
}
