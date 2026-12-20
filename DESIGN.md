---
name: Codecensus Desktop
description: A two-colour appliance-manual setup page for scanning a codebase on your own computer.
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
  band-selected: "#00305A"
  marker-amber: "#F2A900"
typography:
  title:
    fontFamily: "system UI (Hiragino Sans / Yu Gothic UI via platform default)"
    fontSize: "24px"
    fontWeight: 700
    letterSpacing: "0.5px"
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
  label:
    fontFamily: "system UI"
    fontSize: "13px"
    fontWeight: 700
  mono:
    fontFamily: "Menlo, Consolas, Hiragino Sans, Yu Gothic UI, Meiryo, monospace"
    fontSize: "15px"
    fontFeature: "tnum"
rounded:
  page: "4px"
spacing:
  xs: "4px"
  tight: "6px"
  sm: "8px"
  md: "12px"
  lg: "16px"
  xl: "20px"
  step: "18px"
  gutter: "32px"
  apart: "40px"
  measure: "760px"
components:
  button-primary:
    backgroundColor: "{colors.spot-blue}"
    textColor: "{colors.paper}"
    typography: "{typography.heading}"
    rounded: "{rounded.page}"
    padding: "10px 20px"
    height: "48px"
  button-start:
    backgroundColor: "{colors.spot-blue}"
    textColor: "{colors.paper}"
    typography: "{typography.heading}"
    rounded: "{rounded.page}"
    padding: "0 32px"
    height: "56px"
    width: "200px"
  button-tonal:
    backgroundColor: "{colors.answer-tint}"
    textColor: "{colors.spot-blue-deep}"
    typography: "{typography.heading}"
    rounded: "{rounded.page}"
    padding: "10px 20px"
    height: "48px"
  button-outlined:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.spot-blue}"
    typography: "{typography.heading}"
    rounded: "{rounded.page}"
    padding: "10px 20px"
    height: "48px"
  chapter-band:
    backgroundColor: "{colors.spot-blue}"
    textColor: "{colors.paper}"
    typography: "{typography.title}"
    height: "64px"
  answer-field:
    backgroundColor: "{colors.answer-tint}"
    textColor: "{colors.spot-blue-deep}"
    typography: "{typography.body}"
    rounded: "{rounded.page}"
    padding: "6px 6px 6px 14px"
  step-disc:
    backgroundColor: "{colors.sumi}"
    textColor: "{colors.paper}"
    typography: "{typography.heading}"
    size: "34px"
  language-segment-selected:
    backgroundColor: "{colors.band-selected}"
    textColor: "{colors.paper}"
    typography: "{typography.heading}"
    rounded: "{rounded.page}"
    height: "48px"
  figure-caption:
    backgroundColor: "{colors.sumi}"
    textColor: "{colors.paper}"
    typography: "{typography.label}"
    padding: "4px 14px"
---

# Design System: Codecensus Desktop

## Overview

**Creative North Star: "The Two-Colour Manual"**

The desktop app prints its setup page like the setup page of a Japanese appliance manual (取扱説明書). White paper, sumi ink for text and rules, one spot blue for the shell and every action. The page is a short run of numbered steps, each headed by what to do, divided by full-measure sumi rules. Explanation takes the form of a captioned figure that shows what the report prints, not a paragraph about it. Rank comes from weight, reversal and rules, not from a ladder of type sizes.

Density is calm and readable: one 760px column, 15px reading text at a generous 1.7 line height, and a 13px note size for secondary lines. Nothing floats. There are no cards, shadows or button bars. The primary action closes the last step where the reader finishes.

The system is built to survive the accessibility floor in PRODUCT.md: 200% text, the system's high-contrast themes, keyboard focus rings on every control, and very long Japanese paths. Measurements that matter, such as the step disc and the figure's wide/narrow switch, scale with the text scaler. Under high contrast the seed scheme's highest contrast level is used and every border takes the text colour.

**Key Characteristics:**
- Two inks on white: sumi and one spot blue. Amber appears only as a marker.
- Numbered steps with black discs and imperative headings, separated by 1px sumi rules.
- A full-width blue chapter band holds the title, language switch and local-only line.
- Captioned figures framed in a thin sumi line under a reversed (sumi) caption bar that states the figure's claim.
- Secondary detail sits behind page-line disclosures, not on the page.
- Tabular monospace for paths, hashes and counts.
- Square-cut 4px corners everywhere; flat, no shadows.

## Colors

Two-colour print: sumi ink and one spot blue on white paper, a pale blue tint for answers, and amber kept for one job.

### Primary
- **Spot Blue** (spot-blue): the chapter band, every filled button, the figure's leader arrow, the report side of the figure, the legend terms, the disclosure title and chevron, note squares, and the focus ring. It is the scheme's `primary`.
- **Deep Spot Blue** (spot-blue-deep): text and actions printed on the answer tint (`onPrimaryContainer`).
- **Answer Tint** (answer-tint): the background of answer fields, tonal buttons and the drop zone while something is dragged over it (`primaryContainer`).

### Tertiary
- **Marker Amber** (marker-amber): a 4px underline under the part of a path the report replaces. Nowhere else. Under high contrast the marker becomes the text colour.

### Neutral
- **Sumi** (sumi): all text, step discs, step rules, figure frames, figure caption bars, and dividers (`onSurface`).
- **Soft Sumi** (sumi-soft): small labels above figure values (`onSurfaceVariant`).
- **Paper** (paper): the page and text on the band and buttons (`surface`, `onPrimary`).
- **Paper Grey** (paper-grey): the highest surface container. Material controls use it for fills. It is not a layout surface.
- **Rule Grey** (rule-grey): the drop zone's 1px border before a folder is chosen (`outline`).
- **Hairline** (hairline): the thin divider between a figure's diagram and its legend (`outlineVariant`).
- **Band Ink** (band-selected): the selected language segment on the band, spot blue mixed 45% toward black, with white type and a check mark.

Error text and the preflight warning mark use the seed scheme's `error` colour unchanged.

### Named Rules
**The Two Inks Rule.** Text, rules and frames are sumi. Shell and action are spot blue. A third hue appears only as the amber marker, and only under a replaced value.

**The Seeded Scheme Rule.** Every colour comes from `ColorScheme.fromSeed(seedColor: spot-blue)`. The light theme overrides the scheme roles with the values above. The high-contrast themes (light and dark) keep the seed's output at `contrastLevel: 1.0` and set `outlineVariant` to `onSurface`, so every border is as dark as the text. The app has no ordinary dark theme. A dark system without increased contrast keeps the light theme.

**The Own Sheet Rule.** A coloured region (the blue band, the answer tint) is its own sheet of paper. It builds its theme with `themeFromScheme(regionScheme)`, where `primary` is the colour that contrasts with the region. Buttons and focus rings inside it then print in that colour and stay visible, including under high contrast. The band reverses primary and onPrimary, and its selected segment is the deeper band ink, never white: a white focus ring beside a white segment would be invisible. The answer field maps primary to `onPrimaryContainer` and surface to `primaryContainer`. Never place a control on a coloured region under the page theme.

## Typography

**Body Font:** the platform's system UI face (Hiragino Sans on macOS, Yu Gothic UI on Windows), through Material's default text theme. This is a decision, not a gap: bundling one Japanese face so both platforms match was declined to keep the app small (see PRODUCT.md).
**Mono Font:** Menlo, then Consolas, then Japanese UI faces, with tabular figures.

**Character:** a plain, legible Japanese UI face doing all the work at two sizes, beside a tabular monospace that marks anything the machine produces, such as a path, a hash or a count.

### Hierarchy
- **Title** (700, 24px, +0.5px tracking): the app name in the chapter band only.
- **Heading** (700, 15px, 1.6): step headings (imperative: what to do), disclosure titles. Same size as body; weight is the rank.
- **Body** (400, 15px, 1.7): reading text and answer fields.
- **Note** (400, 13px, 1.6): secondary lines, figure legend, figure value labels, disclosure notes, "no folder chosen".
- **Label** (700, 13px): figure caption bars. Buttons use the label at 15px.
- **Mono** (15px, tabular figures): paths, hashes and counts. On the report side of a figure it is 700 and spot blue.

### Named Rules
**The Two Sizes Rule.** The page reads at 15px and notes at 13px. The 24px title is the only other size. Rank comes from weight, reversal or a rule, never from a new size.

**The Machine Text Rule.** Anything the computer produced or will print (paths, hashes, progress counts) is set in the mono style with tabular figures. Prose never is. The mono stack falls back to Hiragino Sans, Yu Gothic UI and Meiryo so Japanese path segments render.

## Layout

One centred column with a maximum width of 760px (`pageMeasure`) and 32px side gutters. Every screen shares the same chapter band (`bandAppBar`): it runs edge to edge while its title and language switch sit on the same 760px measure. The band's toolbar is 64px high (a 48px target plus 8px above and below) so the language switch's focus ring fits. On the scan screen the local-only line sits under the title with 14px below it.

Steps stack vertically with 18px of padding above and below each step. A 1px sumi rule sits above every step except the first. Each step is a row: a 34px disc (scaled with text), a 16px gap, then the heading and content, with 8px between them. The heading's minimum height matches the disc, so the two stay level at any text size.

Spacing rhythm inside steps: 4, 6, 8, 12 and 16px. 12px separates a lead paragraph from its figure, 8px separates a field from its note, 4px separates a figure from its disclosure, and 16px is the padding of the drop zone, whose status note sits beside the choose button (16px apart, wrapping under it when narrow). The start button and the cancel button wrap with 40px between them so cancel stands well apart from start. Progress, cancel and preflight problems appear inside step 3, above the start button, with 16px below them.

The figure's diagram lays out side by side (original 5 : report 4, arrow between) when it is at least 440px times the text scale wide. Narrower, as at 200% text, it stacks with a downward arrow.

## Elevation & Depth

Flat. No surface casts a shadow and nothing floats. The band's surface tint is cleared. Depth is shown the way print shows it: a 1px sumi rule between steps, a 1px sumi frame round a figure, a reversed caption bar, and a tinted field for an answer.

### Named Rules
**The Printed Page Rule.** If it could not be printed in two inks on paper, it does not belong. Separate with rules, frames, tints and reversal, never with shadows or elevation.

## Shapes

Square-cut corners of 4px (`rounded.page`) on buttons, answer fields, the drop zone and segmented buttons. Figure frames and caption bars have square corners. Step discs are the one round form. Note markers inside disclosures are 6px solid squares in spot blue, centred on the first line of the note. The figure's leader arrow is a 2px spot-blue line with a solid triangular head.

The focus ring is a 3px solid line in the region's primary colour, drawn 2px outside the control (`ringWidth` 3, `ringGap` 2) and following the control's own 4px shape. On list tiles it is drawn inside the tile, because the next line of text follows too closely.

## Components

### Buttons
Plain, firm and square-cut.
- **Shape:** 4px corners, minimum 64×48px, 10px × 20px padding, 15px bold label.
- **Filled (primary):** spot blue with white text. It is used for the only action of a step (choose folder before one is chosen) and for start.
- **Start:** filled, at least 200×56px with 32px side padding. It closes step 3.
- **Tonal:** answer tint with deep blue text. It is used for the one recovery action of a preflight problem and, inside an answer field, for its change action (there it is built from the field's own scheme).
- **Outlined:** 1px spot-blue border, used for cancel. The disabled border is sumi at 38%.
- **Focus:** every button draws the focus ring round its own shape while it has keyboard focus (`FocusRingBorder`). The stock tint is not relied on.

### Segmented Buttons (language switch)
- **Style:** 48px-high segments, shrink-wrapped tap target, 4px corners, no check icon. Each name is written in its own language (日本語 / English).
- **On the band:** printed in reverse from the band's own scheme. White outline and type; the selected segment is band ink (spot blue 45% toward black) with a white check mark; a white focus ring is drawn by `FocusRing`. A white selected fill was rejected because the white ring disappears against a white neighbour.

### Answer Field
A chosen value printed the way a manual prints the value you should see. It is a full-width answer-tint strip with 4px corners and 6px/14px padding. It shows "label: " followed by the value in mono, with a tonal change button at the end that wraps under the value when space runs out. The strip carries its own scheme (see The Own Sheet Rule), so the tonal button and its focus ring print in the field's deep blue.

### Drop Zone
Before a folder is chosen it is a 1px rule-grey frame with 16px padding, holding the hint, then the filled choose button with the "no folder chosen" note beside it. While something is dragged over it, the frame becomes 2px spot blue on the answer tint, with an animated change of 120ms. Once a folder is chosen, the step collapses to one answer field.

### Inputs / Fields
A focused outlined input uses a spot-blue border of 4px (ring width + 1) so the change is plainly visible.

### Navigation
The chapter band (`bandAppBar`, shared by the scan and missing-scanner screens): spot blue, edge to edge, 64px high. The 24px bold white title is left-aligned on the page measure, and the language switch sits on the right. On the scan screen the local-only line follows in white with a 20px lock icon.

### Numbered Step (signature)
A 34px circle (scaled) in sumi with the number in white, 15px bold. A finished step prints its disc in outline: paper fill, 2px spot-blue ring and a spot-blue number. The heading beside it is 15px bold. A 1px sumi rule sits above every step but the first.

### Captioned Figure (signature)
A 1px sumi frame. Across the top is a reversed caption bar: sumi fill with a paper-coloured 13px bold caption, padded 4px × 14px. The caption numbers the figure and states its claim for the current level (for example 「図1　名前はハッシュに置き換わります（架空のファイルの例）」). Inside, with 12px × 16px padding, is the diagram (original value on the left, leader arrow, the report's value on the right in bold spot-blue mono), with the amber marker under the replaced part. A hairline divider follows, then a two-row legend at 13px: the term in bold spot blue, a full-width space, then what it covers, 6px apart. The full explanatory notes live in the disclosure under the figure. The figure changes with the setting it explains.

### Page Disclosure
`PageDisclosure`: an expansion tile that reads as a line of the page, not a tile. No dividers, a spot-blue bold 15px title and chevron, 12px horizontal padding, 8px below the opened content, and an inset focus ring. It holds secondary detail: the figure's full notes with the level choice, and "About the saved files" under step 3. Content inside shares the 12px side padding.

### Preflight Problem
Inside step 3 above the start button: a warning mark and the message, both in the scheme's error colour, then one tonal recovery button 12px below.

## Do's and Don'ts

### Do:
- **Do** print every colour from the seeded scheme and its light overrides. Reach for `colorScheme` roles, not new hex values.
- **Do** give a coloured region its own scheme through `themeFromScheme`, with `primary` set to the colour that contrasts with the region, so its buttons and focus ring stay visible.
- **Do** rank text by weight, reversal and rules at 15px and 13px. Reserve 24px for the band title.
- **Do** set paths, hashes and counts in the mono style with tabular figures.
- **Do** explain with a captioned figure (sumi frame, reversed caption bar stating the claim, a short legend) when something can be shown rather than described, and put the longer notes in a page disclosure.
- **Do** head steps with what the reader does (「分析するフォルダーを選ぶ」).
- **Do** build every screen's top on `bandAppBar` and `pageMeasure`.
- **Do** scale fixed measurements that sit beside text (step disc, note marker line, figure breakpoint) with the text scaler.
- **Do** keep 4px square-cut corners and 1px sumi rules.

### Don't:
- **Don't** use shadows, elevation or floating cards. Separate with rules, frames and tints.
- **Don't** add a third hue. Amber marks a replaced value and nothing else, and becomes the text colour under high contrast.
- **Don't** introduce a third body size or a display ladder.
- **Don't** place a button on the blue band or the answer tint under the page theme. Its focus ring would vanish into the region.
- **Don't** add a dark theme by hand. Dark appears only as the seeded high-contrast dark theme.
- **Don't** put the primary action in a floating bar. It closes the last step.
