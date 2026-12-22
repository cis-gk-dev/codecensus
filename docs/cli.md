# Command line

Run `codecensus scan --help` for every option. For the summary object and what to do on each exit code, read [Drive codecensus from a script or an agent](automation.md).

## Roots, filters and progress

Several roots give one combined report by default. With `--per-root`, each root gets its own report and HTML in `<dir>/root-1/`, `<dir>/root-2/` and so on, so a root's real name never appears in the output paths. Only `--privacy plain` names the directories after the roots.

`--include` and `--exclude` take gitignore-style globs, matched against the path relative to each root (`*.min.js`, `vendor/`, `src/**/gen`). With `--include`, a file that matches none is excluded. Excluded files are listed in `coverage` as `skipped` with reason `excluded`, are never read, get no `git.files` record, and do not make the scan partial.

Progress goes to stderr about once a second as `progress: <done>/<total> files scanned`. It never names a file or root.

## HTML report

`codecensus-report.html` is written next to the JSON. It is one self-contained file: inline CSS and JS, the Report's JSON embedded as data, no network requests, so it opens offline and prints. A generic renderer walks the JSON, so a new Report section appears with no HTML change. Section names with no translation show as they are in the JSON. Labels are Japanese or English, chosen from the browser language, with a toggle. A banner at the top shows the privacy level of the scan. Tables show the first 500 rows with a button for the rest. See `docs/benchmark.md` for performance.

## Exit codes

| Code | Meaning |
| ---- | ------- |
| 0 | Scan complete, full coverage. Binary, minified and symlinked files are skipped by design and do not count against coverage. A failed or oversized file that is vendored, generated or ignored by git is recorded and does not count either. |
| 1 | Failure. No report is written. |
| 2 | Usage error (bad flags). |
| 3 | Report written, partial coverage: a first-party file that git does not ignore failed to read, or is text over `--max-file-size`, or a directory was unreadable. `coverage.incomplete_by_extension` counts those files by extension. With `--per-root`, any root being partial gives 3. |
