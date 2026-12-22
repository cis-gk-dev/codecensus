# Drive codecensus from a script or an agent

This page tells a script or an AI agent how to run `codecensus`, read what it
prints, and find out what a Report field means. The collector is offline and
read-only on the scan input. It prints no name found inside the scan tree on
stdout or stderr. The paths it prints are built from your arguments: a scan
path or the resolved `--out` path in an `error:` line, and the report paths
under `--out`. With `--privacy plain`, `--per-root` and several roots, each
report directory is named after the last component of the root's resolved path
(a symlinked root takes its target's name), with `-2`, `-3` added when two
roots share a name, so that name appears in those paths. At the other levels
it is `root-1`, `root-2` and so on.

## Run a scan

```sh
codecensus scan <path>... --out <dir> --summary-json
```

- `--out` is required. The collector creates it and writes
  `codecensus-report.json` and `codecensus-report.html` there.
- `--summary-only` writes `codecensus-summary.json` instead of the full report
  and HTML. It has the same sections and fields, except that the unbounded
  arrays of records are left out: `coverage.files`, `inventory.files`,
  `inventory.unmatched_compile_files`, `tokens.files`, `metrics.functions`, `metrics.types`, `graph.nodes`,
  `graph.edges`, `clones.buckets`, `clones.files`, `git.files`,
  `git.co_change.pairs`, `dependencies.manifests`, `dependencies.dependencies`,
  `dependencies.registries`, `dependencies.artifacts` and `runtimes.targets`.
  Every section stays with its counts, distributions and maps. It validates
  against the schema `codecensus schema --summary` prints. In the stdout
  summary `json_path` names that file and `html_path` is absent.
- `--privacy hashed` is the default. `aggregate` writes counts only. `plain`
  writes real paths and names and also needs `--confirm-plain`. The scan
  records the level in `meta.privacy`.
- With several paths, you get one combined report. With several paths,
  `--per-root` writes one report per root in `<dir>/root-1/`, `<dir>/root-2/`
  and so on, or in directories named after the roots with `--privacy plain`.
  With one path it writes to `<dir>` itself.
- Stdout carries only the summary object, and only with `--summary-json`.
  Progress and messages go to stderr. A line `progress: <done>/<total> files
  scanned` appears about once a second on long scans. With `--per-root` and
  several roots it starts `progress: root <n>/<count>: `.

Print the versions with `codecensus --version` (or `-V`, or `codecensus
version`). The output is two lines: `codecensus <collector version>` and
`schema <schema version>`.

## Read the summary

With `--summary-json`, the collector prints one JSON object on one line to
stdout after every report is written. Read it instead of opening the Report,
which can be tens of megabytes.

```json
{
  "collector_version": "0.2.0",
  "schema_version": "0.41.0",
  "privacy": "hashed",
  "exit_code": 0,
  "outcome": "complete",
  "reports": [
    {
      "root_indexes": [1],
      "json_path": "out/codecensus-report.json",
      "html_path": "out/codecensus-report.html"
    }
  ],
  "totals": { "files": 9, "code": 156, "comments": 6, "blanks": 29 },
  "kinds": {
    "programming": { "files": 7, "code": 140, "comments": 6, "blanks": 25 },
    "data": { "files": 2, "code": 16, "comments": 0, "blanks": 4 }
  },
  "coverage": {
    "files_total": 9,
    "parsed": 9,
    "counted_only": 0,
    "skipped": 0,
    "failed": 0,
    "unreadable_directories": 0,
    "incomplete_first_party": 0
  }
}
```

| Field | Meaning |
| ----- | ------- |
| `collector_version` | Version of the collector binary. |
| `schema_version` | Version of the Report format written. Equals `meta.schema_version` in each report. |
| `privacy` | `aggregate`, `hashed` or `plain`. |
| `exit_code` | The process exit status: `0` or `3`. |
| `outcome` | `complete` for exit code 0. `partial` for exit code 3. |
| `reports` | One entry per report written, in command-line order. |
| `root_indexes` | The scan roots one report covers, counting from 1 in command-line order. One root per report with `--per-root` and several roots, otherwise every root. |
| `json_path` | Path of the JSON report. Written as `--out` and the report directory give it, so a relative `--out` gives a relative path. |
| `html_path` | Path of the HTML report, next to the JSON. Absent with `--summary-only`, which writes no HTML. |
| `totals` | First-party line counts (`inventory.totals`), summed over `reports`. They include data, markup and prose files: JSON lines are `code` and Markdown text is `comments`. Read `kinds.programming` for lines of code. |
| `files` | Number of first-party files with a recognized language that were read and counted, not skipped or failed. |
| `code` | Lines holding code. |
| `comments` | Lines holding only comment text. |
| `blanks` | Empty lines and lines of whitespace only. |
| `kinds` | First-party line counts by language kind (`inventory.kinds`), summed over `reports`. The keys are `programming`, `markup`, `data` and `prose`, after GitHub Linguist's language types, except that SQL, Razor and Blade count as `programming`. A kind with no files has no entry. Added in schema 0.26.0. |
| `coverage` | File counts from each report's `coverage`, summed over `reports`. |
| `files_total` | Files listed under the roots. A file under two roots, or a root passed twice, is counted once per root. |
| `parsed` | Files read and parsed. |
| `counted_only` | Files read and counted, but not parsed. |
| `skipped` | Files recorded but not counted or parsed: binary, oversized, minified, symlink, special, excluded, gitignored (a file that a `.gitignore` inside the root or the root's `.git/info/exclude` matches and git does not track, such as build output or an installed `node_modules` package) or in a nested repository (a clone of another project inside the root). A minified file is read to detect it; the others are not read. Generated and vendored files land here too when they are binary, minified or oversized. |
| `failed` | Files that failed, of any error kind. |
| `unreadable_directories` | Directories that could not be listed. Their contents are unknown. |
| `incomplete_first_party` | First-party files, not ignored by git, that failed or are text over `--max-file-size`. Above zero gives exit code 3. |

The summary holds counts and the paths of the files you asked for. It holds no
identifier that the Report at the same privacy level does not hold. For the
split of `skipped` and `failed` by reason, and for `coverage.files` per file,
open the Report.

When the Report is too large to load, run the scan with `--summary-only` and
read `codecensus-summary.json` instead. It keeps every section, with its
counts, distributions and maps, and leaves out the arrays of records listed
under "Run a scan". It validates against its own schema:

```sh
codecensus schema --summary > summary.schema.json
```

## Handle each exit code

| Code | Meaning | Stdout | What to do |
| ---- | ------- | ------ | ---------- |
| 0 | Scan complete. Every first-party file that git does not ignore was read or skipped by design. | The summary, with `--summary-json`. | Read the report. |
| 1 | Failure. No report is written, except the reports of earlier roots in a `--per-root` run. Causes include a missing scan path, a bad glob, `--privacy plain` without `--confirm-plain`, an `--out` inside a scan root that already holds other files, and an output file that cannot be written. | Nothing. | Read the `error:` line on stderr. Fix the input. Do not retry unchanged. |
| 2 | Usage error: a flag or argument is missing, unknown, or has an invalid value. | Nothing. | Read the `error:` message on stderr. |
| 3 | Report written, partial coverage. A first-party file that git does not ignore failed or is text over `--max-file-size`, or a directory was unreadable. With `--per-root`, any partial root gives 3. | The summary, with `outcome` set to `partial`. | Use the report with care. `coverage.incomplete_first_party` and `coverage.unreadable_directories` count the gaps, and `coverage.incomplete_by_extension` in the report names their extensions. Raise `--max-file-size` or fix permissions and run again. |

Exit code 1 can leave earlier reports of a `--per-root` run on disk. Treat the
run as failed, and do not read the summary, because none is printed.

A scan that exits 0 can still have skipped files: binary, minified, symlinked,
special, excluded, gitignored and nested repository files are not gaps. They are counted in `coverage.skipped`.
A text file over `--max-file-size` is also counted there, and a first-party one
that git does not ignore makes the exit code 3. Generated and vendored
files are not gaps either. A file that a `.gitignore` matches and git does not track, such as an
installed `node_modules` package, is not read and is skipped as
`gitignored`. The others are read and count as `parsed` or
`counted_only`, but a binary, minified or oversized one is skipped like any
other file, and it does not make the exit code 3. `inventory.origins` counts
them by origin, and
`inventory.generated` and `inventory.vendored` hold their line counts apart
from the first-party totals.

## Find what a field means

The Report is one JSON document with these sections: `meta`, `coverage`,
`inventory`, `tokens`, `metrics`, `graph`, `dependencies`, `runtimes`,
`ecosystems`, `clones`, `git`, `invisible_logic`, `tests`, `text`, `secrets`,
`touchpoints` and `infra`. Sections, records and fields in the JSON Schema
have a `description` of what they measure, except the keys of a map keyed by
a closed list and the `status` tag of a `FileCoverage` variant. Where it
applies, the description also gives the unit and what changes at each privacy
level. A test in `src/schema.rs` fails if a description is missing.

```sh
codecensus schema > report.schema.json
codecensus schema --summary > summary.schema.json
jq -r '.properties.coverage.description' report.schema.json
jq -r '."$defs".Coverage.properties.parsed.description' report.schema.json
```

Sections are in `properties` of the root. Each type is in `$defs`, with its
fields in `properties`. A tagged type such as `FileCoverage` also has fields
in the `properties` of each `oneOf` variant. The committed copy is
[`schema/codecensus-report.schema.json`](../schema/codecensus-report.schema.json).
Its `$id` names the schema version. Maps keyed by a closed list (language
names, kinds) have one property per allowed key. Their description is on the
map field.

The Report states facts: counts, versions and relationships. It holds no
score or grade. The thresholds in it are scan settings it records, such as
`meta.options.max_file_size_bytes` and `git.co_change.min_support`.

## Locked package versions

`dependencies.locked_packages` lists exact package versions: one record per package with the source `kind` (`npm`, `bun`, `yarn_classic`, `yarn_berry`, `pnpm`, `composer`, `pub`, `cargo`, `poetry`, `uv`, `pipenv`, `swift_pm`, `gradle_lock`, `nuget_lock`, `requirements_lock`, `packages_config`), `purl` (package URL without version, e.g. `pkg:npm/lodash`), resolved `version`, `direct` (the version a project resolves to), `dev` (true when only development needs it, absent when the lockfile does not tell), `source` (`git`, `url`, `other_registry` or `local`, absent for the public registry) and `lockfile` (absent in `aggregate`). `packages_config` is a legacy manifest declaration, not a lockfile pin; its flat list does not establish dependency depth, and it is not counted in `summary.lockfiles`. A package whose name is in the lists of public names is named in clear in `purl`; others are salted identifiers in `hashed` and named only in `plain`; `aggregate` lists only packages named in clear. A package that is not named is not necessarily private: `dependencies.public_catalog` dates and sizes the lists of public names (common packages, and packages that a public advisory names), and `dependencies.summary.locked_naming` counts the reasons by package system. A package on the public registry that is hashed, and that no project of the scan declares, had no advisory in the OSV database on `public_catalog.advisory_date`, other than a malware one. `dependencies.summary.lockfile_results` counts lockfiles that gave no version, were malformed, were not read or are ignored by git, so a missing package list is not read as an empty one. The summary report leaves `locked_packages` out.

A name on those lists can also come from somewhere else. A clear name says that the name is public, and `source` says where the package came from. The rule in `hashed` and `aggregate` differs by lockfile:

| Lockfile | Another registry (`other_registry`) | Git, URL, path or workspace |
| --- | --- | --- |
| npm, Yarn, Bun, Composer, Cargo, Pipenv, pub | named in clear | not named |
| Poetry, uv | not named | not named |
| SwiftPM | does not apply | a listed `owner/repo` on github.com is named in clear, any other is not |
| pnpm | not stated, so named in clear | not named |
| requirements lockfile | not stated, so named in clear | not named |
| NuGet | not stated, so named in clear | project references are not named |
| Gradle, `packages.config` | not stated, so named in clear | not stated |

`inventory.version_sources` reports extraction denominators independently of successful parsing. Keys are normalized format identifiers such as `cargo_lock`, `bun_lock` or `packages_config`; `detected` counts matching candidate files, and `contributing` counts files that supplied at least one package version. `contributing` is absent in `aggregate` because file identifiers are absent. A file that contributes at least one version can still contain unparsed entries. Unsupported candidates such as `bun.lockb` remain visible with zero contributing files. `inventory.unmatched_compile_count` and `inventory.unmatched_compile_files` identify first-party C# files outside explicit legacy project compile lists; the list is omitted in `aggregate` and summary output.

`secrets.tracking` counts pattern matches by Git path membership at `HEAD` (`present_at_head`, `absent_at_head`, `unknown`). It is a path check only and makes no claim that a matched value was committed.

`touchpoints.providers_by_category` counts the recognized providers per category and holds a zero for each category with none. `touchpoints.external_hosts`, `touchpoints.runtime_dependencies` and `touchpoints.environment_variables` count what the scanner saw, including what no table names: a high `unrecognized` or `unclassified` means that `providers` is incomplete for this repository. `external_hosts.own` counts the product's own addresses, which are in neither of the other two, and `external_hosts.only_in_json` is the part of `unrecognized` that can be data and not a system. `providers` holds what the product uses. A provider that only tests, tooling or documentation name is in `providers_by_role` alone. `external_hosts.unrecognized_names` is written in `plain` only. `touchpoints.http_surface` counts routes by framework convention, so routes that a framework builds at run time are missing from it. `webhook_handlers` and `webhook_handlers_by_signature` never count the same file, so add them. `middleware_paths` are rules in front of the routes and not handlers.

`invisible_logic.created_tables` counts distinct tables: `in_code + in_sql_files - in_both`. `application_targets.<kind>.possible_files` is not in `files`: read it as a target that somebody has to confirm.

`touchpoints.providers` and `touchpoints.browser_automation` separate service SDK or API evidence from browser automation tooling. Release-related file observations in `infra.deployment` (Cloudflare Wrangler configs and Durable Objects markers, Windows project types and installers) and `infra.node_versions` (Docker stages and version files) are paths and counts, not proof of deployments or builds.

## Findings with line ranges

In `plain` privacy only, `secrets.findings` and `touchpoints.findings` list one record per finding with `file` (the relative path), `line_start`, `line_end` (1-based, equal except a multi-line private key block) and the finding's `kind` and `rule` for secrets or `target` (with its closed kind) for touchpoints. `hashed` and `aggregate` leave these two arrays out entirely.

## What stays stable

- The schema version is semver. Within a major version, minor versions only
  add fields. Removing or renaming a field needs a major version. The scan
  writes the version to `meta.schema_version`. Check it before you rely on a
  field.
- Read the Report as open. Ignore keys you do not know. A new minor version
  can add a field, a section, a key to a map keyed by a closed list, such
  as a new language, framework or kind, and a new value to an enum field,
  such as a new build system or type kind. Do not validate with an older
  schema against a newer report.
- A field's meaning and unit do not change under the same name. Descriptions
  can be reworded or made more exact at a minor version.
- The summary object follows the same rule. The fields in the table above keep
  their names and meaning. New fields may appear, so ignore keys you do not
  know.
- The exit codes 0, 1, 2 and 3 keep their meaning.
- Not stable: the text of stderr messages and progress lines, the HTML report,
  and the order of keys in the summary.
- The salt behind `hashed` identifiers is random per report and is not
  written, so hashed identifiers do not match across two scans, or across the
  reports of one `--per-root` run.
