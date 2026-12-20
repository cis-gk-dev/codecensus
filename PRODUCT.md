# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

Inferred mapping: the surface is a Flutter desktop app (`desktop/`) for macOS and Windows with one shared look, not native per OS. No impeccable platform value names desktop; `web` is recorded so no iOS or Android guidance loads. Native desktop affordances (window chrome, drag and drop, system folder picker, menu bar) still apply.

## Users

Staff at a client company, usually not engineers, who are asked to scan their organization's codebase and send the resulting report to a vendor or consultant (for an estimate, an audit, or a migration plan). They run the app once or a few times, on their own computer, and must be able to trust that nothing leaves the machine.

## Product Purpose

Codecensus collects facts about a codebase (file counts, lines per language, function size and complexity, libraries and versions, build and runtime setup) without sending source code anywhere. The desktop app wraps the `codecensus` CLI so a non-developer can pick a folder, press start, and get a report folder (`codecensus-report.html` and `.json`) to hand over. Success: the person finishes a scan on the first try without help and feels sure about what the report reveals.

## Positioning

Offline and open source: the scan runs locally, the app has no network entitlement, and by default names in the report are hashed so the recipient learns structure, not secrets.

## Operating Context

- A one-off task, often prompted by an email from the vendor. The person reads the screen once, closely.
- Folder chosen with the system picker or by drag and drop; one folder per scan.
- Output goes to a new folder under Downloads (macOS) or Documents (Windows), changeable; the person then sends the files themselves.

## Capabilities and Constraints

- Privacy levels: `hashed` (default), `aggregate`, `plain`. `plain` asks for confirmation before every scan; the choice is never saved.
- Preflight checks before a scan (folder exists and is readable, output is writable and not inside the input), each with one recovery action.
- Progress with counts, cancel, partial results, failure screens with next steps.
- Results screen with summary and details tables (not part of the current redesign scope).
- Japanese is the default and source language (ARB template `app_ja.arb`); English is a translation with identical keys.
- Text uses each platform's system fonts (SF/Hiragino on macOS, Segoe UI/Yu Gothic on Windows). Bundling one Japanese font so both platforms match was offered and declined on 2026-12-20, to keep the app small; "one look" means one layout, palette and component set, not identical glyphs.

## Brand Commitments

- Name: Codecensus (コードセンサス). No logo or brand palette exists.
- Japanese-first.

## Evidence on Hand

No testimonials, customers or metrics. The made-up example file path in the privacy explanation is labeled as made up and must stay that way.

## Product Principles

1. The task comes first: choose a folder, start, get the files. Explanation supports the task and never buries it.
2. Show, don't lecture: make privacy concrete (what the report will show) rather than describing it in paragraphs.
3. Trust is earned by being specific and calm, never by alarm.
4. Japanese copy is the source of truth; English says the same things.

## Accessibility & Inclusion

The app already supports 200% text, high contrast themes, full keyboard use with visible focus rings, screen reader semantics and very long Japanese paths (see `docs/desktop-accessibility.md`). These are a quality floor for any redesign.
