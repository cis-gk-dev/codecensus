import ApplicationServices
import Cocoa

// Prints the accessibility tree that macOS (and so VoiceOver) sees for one
// running app: role, title, description, value, help and state of each element.
// It reads by process id and shows no permission dialog: when the terminal
// running it has no accessibility permission it says so and stops. A Flutter
// macOS app builds its accessibility tree only once a client such as VoiceOver
// asks, so this sets the app's `AXEnhancedUserInterface` flag, as VoiceOver
// does, for the life of that process; it changes nothing else. The menu bar is
// left out (it is the system's and the runner's, see MenuLanguage.swift).
//
//   swiftc -o /tmp/ax_dump desktop/tool/ax_dump.swift && /tmp/ax_dump <pid>
//
// The tree is what the app exposes, not what VoiceOver says aloud; the wording
// VoiceOver builds from it still needs a person to hear (docs/desktop-accessibility.md).

guard CommandLine.arguments.count == 2, let pid = pid_t(CommandLine.arguments[1]) else {
  FileHandle.standardError.write(Data("usage: ax_dump <pid>\n".utf8))
  exit(2)
}
guard AXIsProcessTrusted() else {
  print("not trusted: this terminal has no accessibility permission; nothing read")
  exit(3)
}

func attribute(_ element: AXUIElement, _ name: String) -> AnyObject? {
  var value: CFTypeRef?
  guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else {
    return nil
  }
  return value
}

func describe(_ element: AXUIElement) -> String {
  var parts: [String] = []
  let role = attribute(element, kAXRoleAttribute) as? String ?? "?"
  parts.append(role)
  if let sub = attribute(element, kAXSubroleAttribute) as? String { parts.append("(\(sub))") }
  for (label, name) in [
    ("title", kAXTitleAttribute), ("desc", kAXDescriptionAttribute),
    ("help", kAXHelpAttribute), ("id", kAXIdentifierAttribute),
  ] {
    if let text = attribute(element, name) as? String, !text.isEmpty {
      parts.append("\(label)=\"\(text)\"")
    }
  }
  if let value = attribute(element, kAXValueAttribute) {
    let text = "\(value)"
    if !text.isEmpty { parts.append("value=\"\(text)\"") }
  }
  if let enabled = attribute(element, kAXEnabledAttribute) as? Bool, !enabled {
    parts.append("DISABLED")
  }
  if let focused = attribute(element, kAXFocusedAttribute) as? Bool, focused {
    parts.append("FOCUSED")
  }
  if let selected = attribute(element, kAXSelectedAttribute) as? Bool, selected {
    parts.append("SELECTED")
  }
  var actions: CFArray?
  if AXUIElementCopyActionNames(element, &actions) == .success,
    let names = actions as? [String], !names.isEmpty
  {
    parts.append("actions=\(names.map { $0.replacingOccurrences(of: "AX", with: "") })")
  }
  return parts.joined(separator: " ")
}

func walk(_ element: AXUIElement, depth: Int, budget: inout Int) {
  if budget <= 0 { return }
  if attribute(element, kAXRoleAttribute) as? String == kAXMenuBarRole { return }
  budget -= 1
  print(String(repeating: "  ", count: depth) + describe(element))
  guard let children = attribute(element, kAXChildrenAttribute) as? [AXUIElement] else { return }
  for child in children { walk(child, depth: depth + 1, budget: &budget) }
}

let app = AXUIElementCreateApplication(pid)
for flag in ["AXEnhancedUserInterface", "AXManualAccessibility"] {
  _ = AXUIElementSetAttributeValue(app, flag as CFString, kCFBooleanTrue)
}
// The tree can take a moment to appear after the flag is set: wait for the
// window's content group to have children, for at most five seconds.
func contentHasChildren() -> Bool {
  guard let windows = attribute(app, kAXWindowsAttribute) as? [AXUIElement] else { return false }
  for window in windows {
    for child in attribute(window, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
      if (attribute(child, kAXChildrenAttribute) as? [AXUIElement])?.isEmpty == false,
        attribute(child, kAXRoleAttribute) as? String == kAXGroupRole
      {
        return true
      }
    }
  }
  return false
}
for _ in 0..<10 where !contentHasChildren() { Thread.sleep(forTimeInterval: 0.5) }
var budget = 4000
walk(app, depth: 0, budget: &budget)
