import Foundation

// Runs PanelState.clear (the code the app ships) on a preferences domain seeded
// the way AppKit's open panel seeds it, then reads the domain back through
// `defaults export`, which asks the preferences daemon as any other process
// would. Built and run by tool/test_panel_state.sh.

func fail(_ message: String) -> Never {
  FileHandle.standardError.write(Data("FAIL: \(message)\n".utf8))
  exit(1)
}

func exported(_ suite: String) -> [String: Any] {
  let task = Process()
  task.executableURL = URL(fileURLWithPath: "/usr/bin/defaults")
  task.arguments = ["export", suite, "-"]
  let pipe = Pipe()
  task.standardOutput = pipe
  task.standardError = FileHandle.nullDevice
  do { try task.run() } catch { fail("cannot run defaults: \(error)") }
  let data = pipe.fileHandleForReading.readDataToEndOfFile()
  task.waitUntilExit()
  guard
    let plist = try? PropertyListSerialization.propertyList(from: data, options: [], format: nil)
      as? [String: Any]
  else { fail("defaults export gave no plist for \(suite)") }
  return plist
}

let suite = "jp.codecensus.panel-state-check-\(UUID().uuidString)"
guard let defaults = UserDefaults(suiteName: suite) else { fail("no defaults suite") }
defer { defaults.removePersistentDomain(forName: suite) }

let folder = FileManager.default.temporaryDirectory
  .appendingPathComponent("panel-state-check-\(UUID().uuidString)")
try! FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: folder) }

// A real bookmark of a real folder, as the panel stores it.
let bookmark = try! folder.bookmarkData()
for key in PanelState.folderKeys { defaults.set(bookmark, forKey: key) }
defaults.set("{880, 448}", forKey: "NSNavPanelExpandedSizeForOpenMode")

let before = exported(suite)
for key in PanelState.folderKeys where before[key] == nil {
  fail("seeding did not write \(key), so the check proves nothing")
}
if !PanelState.folderKeys.contains("NSOSPLastRootDirectory") {
  fail("NSOSPLastRootDirectory is not cleared")
}

PanelState.clear(defaults)

let after = exported(suite)
for key in PanelState.folderKeys where after[key] != nil {
  fail("\(key) is still in the preferences after clear")
}
if after["NSNavPanelExpandedSizeForOpenMode"] as? String != "{880, 448}" {
  fail("clear removed a key that holds no path")
}
print("ok: \(PanelState.folderKeys.count) folder keys removed, window size kept")
