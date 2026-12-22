<h1><img src="site/assets/mark.svg" width="30" height="30" alt=""> codecensus</h1>

codecensus scans a codebase on your own machine and writes a report of facts about it: size, complexity, dependencies, duplication, tests, git history and infrastructure.

It never connects to a network and never runs the code it scans. The report contains no source code, and file and function names are hashed unless you ask for them. That makes it something you can send to a vendor or an auditor who may not see the code itself.

[Download](https://github.com/cis-gk-dev/codecensus/releases/latest) · [Report reference](docs/report-reference.md) · [Privacy](docs/privacy.md) · [Scripts and agents](docs/automation.md)

## What a report shows

This is one function from this repository, scanned at each privacy level.

| | `plain` | `hashed` (default) | `aggregate` |
| :-- | :-- | :-- | :-- |
| File | `src/engine/ranges.rs` | `1f16ee3640d07402` | |
| Function | `Spec.parse` | `46403f56cbe60310` | |
| Lines | 79 | 79 | in totals only |
| Cyclomatic complexity | 31 | 31 | in totals only |
| Cognitive complexity | 33 | 33 | in totals only |

The hashes use a random salt that is never written down, so they differ in every scan. Well-known public packages such as `lodash` keep their names at every level. [Privacy and identifiers](docs/privacy.md) has the exact rules.

## Install

**Desktop app.** Get the `.dmg` for macOS or the `-setup-…-x64.exe` for Windows from the [latest release](https://github.com/cis-gk-dev/codecensus/releases/latest). Choose a folder, start the scan, and send the two files it writes. The app is in Japanese and English.

**Command line.** Each release has an archive with one executable:

| System | Archive |
| :-- | :-- |
| macOS, Apple silicon | [`codecensus-aarch64-apple-darwin.tar.xz`](https://github.com/cis-gk-dev/codecensus/releases/latest/download/codecensus-aarch64-apple-darwin.tar.xz) |
| macOS, Intel | [`codecensus-x86_64-apple-darwin.tar.xz`](https://github.com/cis-gk-dev/codecensus/releases/latest/download/codecensus-x86_64-apple-darwin.tar.xz) |
| Linux x64 | [`codecensus-x86_64-unknown-linux-musl.tar.xz`](https://github.com/cis-gk-dev/codecensus/releases/latest/download/codecensus-x86_64-unknown-linux-musl.tar.xz) |
| Windows x64 | [`codecensus-x86_64-pc-windows-msvc.zip`](https://github.com/cis-gk-dev/codecensus/releases/latest/download/codecensus-x86_64-pc-windows-msvc.zip) |

**From source.** This builds the current `main`, which can be ahead of the release:

```sh
cargo install --locked --git https://github.com/cis-gk-dev/codecensus codecensus
```

The macOS and Windows builds are not signed yet, so the system warns before the first start. [Verify before you run](docs/verify-before-you-run.md) shows how to check the checksum, the GitHub build attestation and the Sigstore signature. The [macOS notes](docs/desktop-macos-bundle.md#opening-an-unsigned-app) explain how to open the app.

## Usage

```sh
codecensus scan ./my-project --out ./report
```

For this repository, that prints:

```text
scanned 3534 files (905 counted, 2629 skipped, 0 failed), 109317 lines of code
```

`./report` now holds two files with the same facts:

- `codecensus-report.html` opens in a browser, offline, and prints. It is in English and Japanese.
- `codecensus-report.json` follows a [published schema](schema/codecensus-report.schema.json).

| Option | Effect |
| :-- | :-- |
| `--privacy aggregate` | Write totals and distributions, with no identifiers |
| `--privacy plain --confirm-plain` | Write real paths and names |
| `--include <GLOB>`, `--exclude <GLOB>` | Choose files, in gitignore syntax |
| `--per-root` | Write one report for each path instead of a combined one |
| `--summary-only` | Leave out the records of single files and functions |
| `--summary-json` | Print a JSON summary to stdout |

The exit code is 0 for a complete scan and 3 when a report was written but some of the project's own files could not be read or were too large. The [command line page](docs/cli.md) has the rest.

## What it records

| Topic | Facts | Report sections |
| :-- | :-- | :-- |
| Size | Files, lines and tokens by language, with generated and vendored code apart | `inventory` `tokens` `text` |
| Code | Length, complexity and nesting of every function, duplication, import and inheritance graph | `metrics` `clones` `graph` |
| Dependencies | Declared and locked versions, runtimes, frameworks | `dependencies` `runtimes` `ecosystems` |
| Operations | Databases, outside services, containers, CI, infrastructure as code | `touchpoints` `infra` |
| Tests | Test files, functions, assertions, skipped tests | `tests` |
| History | Commits, author counts, files that change together | `git` |
| Risk | Counts of likely secrets, without their values. SQL and generated code that a source review misses | `secrets` `invisible_logic` |
| The scan itself | Commit, settings, and every file that was skipped or failed | `meta` `coverage` |

Lines are counted for every recognized language. Function metrics and the dependency graph cover C#, Dart, Java, JavaScript, Kotlin, PHP, Python, Rust, Swift and TypeScript.

codecensus gives no scores or grades. A report states what is in the files. It cannot show that a build works or that a deployment is live. The [report reference](docs/report-reference.md) says how each number is counted.

## Security

[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/cis-gk-dev/codecensus/badge)](https://scorecard.dev/viewer/?uri=github.com/cis-gk-dev/codecensus)

To enforce the offline claim yourself, [run the scan in a container without a network](docs/verify-before-you-run.md#run-in-isolation). Report vulnerabilities through the [security policy](SECURITY.md).

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/). Signing is not active yet. The [code signing policy](docs/code-signing-policy.md) has the status.

## Contribute

[CONTRIBUTING.md](CONTRIBUTING.md) explains how to add an extractor and which checks to run. The desktop app has [its own README](desktop/README.md), and the [benchmark](docs/benchmark.md) records scan times.

Licensed under [Apache-2.0](LICENSE).
