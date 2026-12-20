---
version: 1
slug: "desktop-lib-ui-scan-screen-dart"
primary_target: "desktop/lib/ui/scan_screen.dart"
related_targets: ["desktop/lib/ui/privacy_step.dart","desktop/lib/ui/app_theme.dart"]
---

# Scan screen (desktop app setup surface)

Scope: the desktop app's scan screen (`desktop/lib/ui/scan_screen.dart`, `privacy_step.dart`, theme in `app_theme.dart`). Mode: Operate. Result, summary and details screens inherit the theme but keep their layout for now.

Audience and job: client staff, mostly not engineers, scanning a codebase once to send the report to a vendor. Task: choose a folder, understand what the report shows, confirm where it is saved, start. Constraints: Japanese-first copy, 200% text, high contrast theme, keyboard focus rings, screen reader semantics, 260-character Japanese paths, one look for macOS and Windows.

## Direction contract

THESIS: The scan is the setup page of a Japanese appliance manual (取扱説明書): three numbered steps and one captioned figure that shows exactly what the report prints. It refuses the stock Material form of stacked headed sections with paragraphs and a floating button bar.

OWN-WORLD: Two-colour print. Sumi ink on white paper, one spot blue carrying the shell (a full-width chapter band holding title, language switch and the local-only line) and every action; a pale blue tint for answer fields; caution amber only to mark the part of a path that gets replaced. Square-cornered rules, black step discs, thin black figure frames with a reversed caption bar. Tabular monospace for paths, hashes and counts. At most two text sizes plus the title; rank by weight, reversal and rule.

STORY: The visitor sees at once that there are three steps, that nothing leaves the computer, and what a name looks like in the report. They choose a folder, glance at the figure, and press 分析を開始 at the end of step 3.

FIRST VIEWPORT: Blue band at the top (title left, 日本語/English right, local-only line under the title). Below on white: step ① folder (drop target and button; once chosen, a one-line answer field with 変更), step ② what the report contains (one short paragraph, Figure 1 with leader arrow original path to hash, legend of kept vs replaced, disclosure 名前の扱いを変える for the level choice), step ③ save location (answer field with 変更, one note) ending in the primary 分析を開始 button. Progress, cancel and preflight problems appear inside step ③ beside the button. Signature move: Figure 1, the manual-style captioned diagram, which changes with the privacy level.

FORM: Japanese appliance manual setup page; position 5 of the ordered grounded list (assigned by the roll); seed:b0b356f58cacbdff.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
