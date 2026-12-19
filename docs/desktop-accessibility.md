# Desktop app accessibility audit (#71)

What was checked on every screen of the desktop app (`desktop/`), how, what
failed before the change, and what a person still has to check with a real
screen reader. Both languages (日本語 and English) were checked in every cell.

## Method

| Check | How | Where |
|---|---|---|
| 200% text, no clipped or overflowing text | Widget test with the platform text scale at 2.0, every screen, scrolled end to end; fails on an overflow exception, on a paragraph cut off in height, and on an ellipsis with no tooltip | `desktop/test/accessibility_test.dart` |
| 200% text and high contrast together | Same, with the system high-contrast flag on (the app switches to its high-contrast theme) | same |
| Text contrast in high contrast | `meetsGuideline(textContrastGuideline)` | same |
| Labeled tap targets | `meetsGuideline(labeledTapTargetGuideline)` | same |
| Tap target size | `meetsGuideline(androidTapTargetGuideline)`, 48 by 48, read from the top of the page (the guideline measures a control cut off at the edge of the view as small) | same |
| Colors of the themes | WCAG ratios of each text pair (4.5:1 normal, 7:1 high contrast), borders and focus ring (3:1), and that the app picks the high-contrast theme when the system asks | `desktop/test/high_contrast_theme_test.dart` |
| Keyboard | Tab order and reach, Enter and Space, Escape on the dialog, arrow keys in the privacy choice and the tables, nothing hidden takes the focus, a whole scan with no mouse | `desktop/test/keyboard_test.dart` |
| Focus indicator | Every Tab stop of every screen, normal and high contrast: the pixels that change by 3:1 or more between focused and unfocused cover at least a 2 px line round the control (WCAG 2.2 "Focus Appearance"). A 10% tint or a lighter fill fails | `desktop/test/keyboard_test.dart`, `focusProblem` in `desktop/test/a11y_support.dart` |
| Tab cycle and scrolling | Two full Tab cycles forward and two backward on the result screen and on the details view, at 100% and 200% text: every control on every cycle, each scrolled into view with its focus ring. The result's heading is in view after each of three scans in a row | `desktop/test/tab_cycle_test.dart` |
| Names, roles, announcements | The semantics of each control, heading, live region and table row | `desktop/test/semantics_test.dart` |
| 200+ character Japanese path | 260 characters of Japanese path on the folder, output folder and result screens, wrapped whole and never ellipsized | `desktop/test/long_paths_test.dart`, and the screens of the matrix |
| Long values in the details tables | Tooltip with the whole value, select all and copy, grid scrolled from the keyboard; at 200% the second column's heading shows beside the first | `desktop/test/details_long_values_test.dart` |
| The real app | The macOS app with the bundled scanner, real fonts, 200% text and high contrast, scanning a folder under a 260-character Japanese path: no clipped text, screenshots and the semantics tree of the real engine | `desktop/integration_test/accessibility_app_test.dart` |

The widget tests draw with the Ahem test font, whose glyphs are as wide as the
font size. A width check that passes there passes for any font with narrower
glyphs; it does not stand in for the real fonts, which the integration test
covers. macOS has no system text-size setting, so 200% on the real app is the
test's override of the text scale, read by the app the way it reads a real one.

## Before and after, per screen

Measured by running the matrix against the unchanged app (74 of 102 cells
passed, 28 failed), then after the changes (102 of 102). A cell is `pass` in
both languages unless it says otherwise.

| Screen | 200% text | 200% + high contrast | Text contrast (HC) | Labels | 48x48 targets |
|---|---|---|---|---|---|
| idle | pass | pass | pass | pass | FAIL, fixed |
| folder chosen, 200-character Japanese path | pass | pass | pass | pass | FAIL, fixed |
| privacy choice open | pass | pass | pass | pass | FAIL, fixed |
| plain confirmation dialog | pass | pass | pass | pass | pass |
| scanning | FAIL, fixed | FAIL, fixed | pass | pass | FAIL, fixed |
| cannot start | pass | pass | pass | pass | FAIL, fixed |
| failed, raw output open | pass | pass | FAIL, fixed | pass | FAIL, fixed |
| result, partial, 200-character folders | pass | pass | pass | pass | FAIL, fixed |
| details, plain, long values | FAIL, fixed | FAIL, fixed | pass | pass | FAIL, fixed |
| missing scanner | pass | pass | pass | pass | FAIL, fixed |

Every 48x48 failure was the 日本語 / English switch in the app bar (32 px high).

What changed, by cause:

- The language switch is 48 px high, has a name ("Display language") and speaks each language's name in that language.
- Every control shows the same focus indicator while it has the keyboard focus: a 3 px ring in the primary color, 2 px outside the control, or 2 px inside the edge of a list tile, whose next line of text follows too closely (`lib/ui/focus_ring.dart`). Buttons get it from the theme (`lib/ui/app_theme.dart`); segments, list tiles and the details tables draw it with `FocusRing`; a text field's focused border is 4 px. On the partial-result card the ring and the retry button take the card's text color. The stock indicators (a 10% tint, a slightly lighter fill, a 2 px border) were hard to see, Start most of all.
- The scanning line wraps at 200% instead of overflowing; the status is a live region, the changing count is not.
- The details search hint wraps (`hintMaxLines: 2`); the table row height, column widths and table height follow the text scale.
- The partial-result card and the raw scanner output use the `on...Container` text colors, so they keep their contrast in high contrast.
- `lib/ui/app_theme.dart` gives the system's high-contrast request its own scheme (contrast level 1.0, borders as dark as the text).
- The missing-scanner screen scrolls.
- Tab order follows the page (result, folder, privacy, output, then the bar with Start). The default order jumped between the bar and the tall tables. A hidden Summary or Details view takes no focus.
- The page is built whole (`SingleChildScrollView`), not as a lazy list. In the lazy list a control scrolled out of view was disposed, so after one Tab cycle Summary, Details, the two report buttons and Choose a folder dropped out of the cycle in both directions. The details tables still build only the rows in view.
- The focused control and its ring are scrolled into view on either side. Tab traversal only scrolls in the direction of travel, so a control reached by wrapping round the app bar or the start bar stayed above or below the view.
- Each details table is one Tab stop. Arrow, Page Up/Down, Home and End scroll it, Ctrl or Cmd + A and C select and copy, and it has a name ("... scroll with the arrow keys") and a visible focus border. Before, a table could not be reached from the keyboard.
- After a scan, the top of the result (or of the reason there is none) is brought to the top of the view, and the summary's heading into view below it at large text. Before, the lazy list kept the folder section in place when the result appeared above it, so after the first scan of a session only the end of the result showed.
- At 200% no column of a details table is wider than half the table, so the next column shows beside it and the table reads as one that scrolls sideways. Before, the second column's heading started at the window edge.
- Headings are headings; the result, a failure and a cancelled scan are live regions; a table row is read as "column: value, column: value".

## The four findings

1. Long identifiers in the details tables were ellipsized with no way to read them. Each cell now has a tooltip with the whole value, and the table is a selection area (select and copy). Tests: `details_long_values_test.dart`.
2. The dependency search matched fields that are not shown (visibility, system), although the hint says it searches the items shown. It now matches exactly the columns shown. Tests: `report_details_test.dart` (over all nine fixture reports, and a synthetic report whose hidden fields hold unique tokens; the second fails on the old code), `details_view_test.dart` (typing `declared_in_scan` finds nothing).
3. `details_worker.dart` did not close the `first` ReceivePort after start. The port is now closed explicitly. This was not an observable leak: a subprocess that starts and disposes a worker exits by itself on the old code too (`first.first` closes its port when it is cancelled). The test `starting and disposing a worker leaves no port open` guards against a real leak later and passes before and after.
4. macOS renames the menu item "Preferences…" to "Settings…" before `MenuLanguage` reads titles, so the Japanese menu showed "Settings…". `"Settings…": "設定…"` is in the table, and `tool/menu_language_check/main.swift` now runs the whole check twice, once on the menu from the xib and once after renaming the item the way macOS does. With the new row removed, the check fails.

## The real app

The integration test passes in both languages on the macOS debug app with the bundled scanner: 200% text, high contrast, a 260-character Japanese folder path, every screen from idle to the details view scrolled end to end with no clipped text. Screenshots were taken from the window's render boundary (real glyphs, system CJK font) and read: text wraps, the path wraps over lines, the Start button stays on screen, the language switch is whole.

The keyboard fixes were checked on the macOS debug app with the bundled scanner, with keys sent to the app's pid and the window captured by its id: a scan started from the keyboard shows the result's top and heading after the first scan, at 100% and at 200% with high contrast; two forward Tab cycles on the result reach every control, each scrolled into view with its ring; at 200% the details table shows its first two column headings in full, and later headings may be cut off at the right edge until the table is scrolled sideways. Shift+Tab could not be sent this way (the injected Shift was not seen as held), so the backward cycles are covered by the widget tests only.

Reading the app's accessibility tree from outside the process (`desktop/tool/ax_dump.swift`, AXUIElement by pid, no permission prompt) showed only the window shell. A Flutter macOS app builds that tree only when an accessibility client turns it on, with the `AXEnhancedUserInterface` flag, as VoiceOver does. The engine crash seen while doing that (`flutter::AccessibilityBridge::CreateRemoveReparentedNodesUpdate`, EXC_BAD_ACCESS, Flutter 3.47.5) comes from the test harness, not the shipped app. It happens when the flag is set from outside while `flutter test` runs `accessibility_app_test.dart`, which has already called `tester.ensureSemantics()`, so the framework sends incremental updates to a bridge that only started mid-run. In the independent check of PR #90, on the plain debug app launched from its binary, setting the same flag by pid in the idle state, after a result and in the details view, then pressing Tab and switching views many times, did not crash, and the tree showed the language switch, the section headings and Start. A real screen reader and a release build were not checked; see below.

What the real engine reports for the app is the framework's semantics tree, written by the integration test next to each screenshot: for the language switch, a group labeled "Display language" holding two buttons with their language attached, one selected; section headings as headers; and so on.

## What a person must still check

Nothing below was done by a person with a screen reader. These need VoiceOver on macOS, and NVDA or Narrator on Windows.

| Check | What to look for |
|---|---|
| Start the app with VoiceOver already on, then turn VoiceOver on while the app is open | The app does not crash (the crash above was the test harness; this confirms it with VoiceOver itself). If it does, note the macOS version and attach the crash report |
| Move through the idle screen with VO + arrow keys | Each control is read with its name and role: language switch ("Display language", then 日本語 and English, one selected, spoken in Japanese and English), choose folder, advanced settings, output folder, Start |
| Choose a folder, start a scan | "Scanning" is announced once; the count is not read on every change; the result heading is announced when it appears |
| Open the details view, Tab to a table | The table is announced by name; a row is read as column and value pairs; arrow keys scroll it |
| Read a 200-character Japanese path | It is read in Japanese, not letter by letter |
| Windows: NVDA and Narrator through the same steps | Same as above; Flutter's Windows bridge is a different code path |
| Windows high-contrast themes and the macOS "Increase contrast" setting, a real text-size setting on Windows (150%, 200%) | The app follows them as the tests assume |

## Reproduce

```sh
cd desktop
flutter test test/accessibility_test.dart test/keyboard_test.dart test/tab_cycle_test.dart \
  test/semantics_test.dart test/long_paths_test.dart test/details_long_values_test.dart \
  test/high_contrast_theme_test.dart
tool/test_menu_language.sh
cargo build --manifest-path ../Cargo.toml
flutter test integration_test/accessibility_app_test.dart -d macos \
  --dart-define=FIXTURE_DIR="$PWD/../fixtures/mixed-small" --dart-define=SHOT_DIR=<empty folder>
swiftc -o /tmp/ax_dump tool/ax_dump.swift   # then: /tmp/ax_dump <pid>
```
