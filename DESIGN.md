---
name: Codecensus Desktop
description: One calm screen that fits the window, shows one stage at a time, and keeps every explanation one click away.
colors:
  spot-blue: "#0058A3"
  spot-blue-deep: "#00325E"
  answer-tint: "#E8F0F8"
  sumi: "#1A1A1A"
  sumi-soft: "#4A4A4A"
  paper: "#FFFFFF"
  paper-grey: "#F1F3F5"
  rule-grey: "#6B6B6B"
  hairline: "#C9CDD2"
typography:
  title:
    fontFamily: "system UI (Hiragino Sans / Yu Gothic UI via platform default)"
    fontSize: "24px"
    fontWeight: 700
  heading:
    fontFamily: "system UI"
    fontSize: "15px"
    fontWeight: 700
    lineHeight: 1.6
  body:
    fontFamily: "system UI"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.7
  note:
    fontFamily: "system UI"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.6
  number:
    fontFamily: "Menlo, Consolas, Hiragino Sans, Yu Gothic UI, Meiryo, monospace"
    fontSize: "32px"
    fontWeight: 700
    fontFeature: "tnum"
  mono:
    fontFamily: "Menlo, Consolas, Hiragino Sans, Yu Gothic UI, Meiryo, monospace"
    fontSize: "13px"
    fontFeature: "tnum"
rounded:
  page: "8px"
spacing:
  sm: "8px"
  md: "12px"
  lg: "20px"
  xl: "28px"
  gutter: "32px"
  measure: "680px"
components:
  button-start:
    backgroundColor: "{colors.spot-blue}"
    textColor: "{colors.paper}"
    typography: "{typography.heading}"
    rounded: "{rounded.page}"
    height: "56px"
    width: "100%"
  button-tonal:
    backgroundColor: "{colors.answer-tint}"
    textColor: "{colors.spot-blue-deep}"
    rounded: "{rounded.page}"
    height: "48px"
  folder-panel:
    backgroundColor: "{colors.paper}"
    borderColor: "{colors.hairline}"
    rounded: "{rounded.page}"
    minHeight: "180px"
  folder-panel-chosen:
    backgroundColor: "{colors.answer-tint}"
  top-bar:
    backgroundColor: "{colors.paper}"
    borderBottom: "{colors.hairline}"
    height: "64px"
---

# Design System: Codecensus Desktop

## Overview

**North star: "One screen, one decision."** The person who runs this app is not an engineer and runs it once. They should understand the screen in three seconds and never scroll. The window shows one stage at a time, centred on a 680px column:

1. **Setup.** A large folder panel (drop or choose), two settings in label–control rows (名前, 保存先), and one full-width start button.
2. **Scanning.** The folder panel becomes the progress panel; the start button becomes cancel. The settings stay in place, disabled, so nothing jumps.
3. **Done.** A title with 新しい分析 beside it, three big numbers (files, lines of code, languages), bars for the top four languages, and the actions: open the report, open the folder, 詳細.
4. **Failure.** What happened, what to do, one or two buttons and 戻る.

Every longer explanation lives one click away: an info button opens a short dialog (privacy notes, what stays on disk), and 詳細 opens a dialog with the full summary and the tables for information security staff. The screen itself carries labels, values and actions only.

At ordinary text sizes nothing scrolls. At 200% text the stage scrolls inside the window rather than clip, and the focused control is kept in view with its focus ring.

## Colors

One spot blue on white, with sumi ink for text. Every colour comes from `ColorScheme.fromSeed(seedColor: spot-blue)` with light overrides (`appTheme` in `lib/ui/app_theme.dart`).

- **Spot Blue** (`primary`): filled buttons, the selected segment's outline, icons, language bars, the hashed example, focus rings.
- **Answer Tint** (`primaryContainer`): a chosen folder, the progress panel, tonal buttons, the drop highlight, the empty part of a bar.
- **Sumi / Soft Sumi** (`onSurface` / `onSurfaceVariant`): text; soft sumi for notes, the local-only line and number labels.
- **Hairline** (`outlineVariant`): the top bar's bottom border and the empty folder panel's frame.
- **Error** (seed `error`): failure titles, preflight problems, drop refusals, the partial-scan line.

High contrast uses the seed at `contrastLevel: 1.0` with every border as dark as the text. There is no ordinary dark theme.

## Typography

The platform's system UI face (Hiragino Sans on macOS, Yu Gothic UI on Windows) at 15px for reading and 13px for notes. The done title is 24px. Big numbers on the done stage are 32px bold tabular mono. Paths, hashes and counts are mono; prose never is.

## Layout

- Top bar: 64px (grows with text so the language switch fits), white with a hairline. App name, a lock icon with 「このパソコンの中だけで分析します」, and the language switch at the right edge.
- Body: one column, max 680px, 32px side gutters, centred vertically and horizontally.
- Setup spacing: 28px under the folder panel, 20px between settings, 32px above the start button. Setting labels sit in an 88px column (scaled with text); in a narrow column they stack above the control.

## Shapes and depth

8px corners on buttons, panels and dialogs. Flat: no shadows on the page. Dialogs use Material's default elevation.

## Components

- **Folder panel.** Empty: hairline frame, folder icon, 「フォルダーをここにドロップ」, 「または」, filled 「フォルダーを選ぶ」. Dragging: 2px blue frame on the tint, 「ドロップして選択」. Chosen: tint, folder icon, folder name (heading) over the full path (mono note), tonal 変更. The choose and change buttons are one element (a `GlobalKey`) so focus stays on it.
- **Privacy choice.** A three-segment switch (ハッシュ化 / 集計のみ / そのまま), an info button, and one note line: what the level does, then the made-up file's path → what the report prints.
- **Save location.** The path in mono, a text button 変更 (spoken: 保存先を変更) and an info button.
- **Start button.** Full width, 56px, disabled until a folder is chosen. During a scan an outlined 分析を中止 of the same size takes its place.
- **Numbers.** Value over label, no frames. Each is one spoken phrase.
- **Language bars.** Name, a 10px rounded bar scaled to the largest language, lines of code at the end. Four at most, then 「ほかN言語」.
- **Info dialog.** Title, short paragraphs, one 閉じる button with the focus.
- **Details dialog.** Full-window inset dialog: title, close button, then the partial-scan notice, the privacy banner and the サマリー / 詳細 views, scrolling inside.
- **Focus.** Every control draws a 3px ring 2px outside it (`FocusRingBorder` for themed buttons, `FocusRing` for segmented buttons and icon buttons).

## Do's and Don'ts

- **Do** fit each stage in the window at 100% text. If it does not fit, move text into a dialog before shrinking anything.
- **Do** keep labels to a few words and put sentences in an info dialog.
- **Do** keep the primary action full width at the bottom of the setup stage.
- **Do** use the seeded scheme's roles, not new hex values.
- **Don't** add a section to the main screen that needs reading to act. The details dialog is where depth goes.
- **Don't** add cards, shadows or badges on the page.
- **Don't** add a dark theme by hand; dark appears only as the seeded high-contrast dark theme.
