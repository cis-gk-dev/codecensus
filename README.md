# codecensus

Offline, open-source collector that extracts code and orchestration facts from a codebase, without sending source code anywhere.

See the spec in issue #1. Licensed under [Apache-2.0](LICENSE). The repository includes no vendored MPL-2.0 source.

## Evidence coverage in schema 0.40

`inventory.version_sources` counts recognized lockfiles and exact-version inventories by file name. The `detected` count does not depend on successful parsing. `contributing` counts files that supplied at least one package version. It is unknown when the report has no file identifiers. A positive count does not prove that all versions were extracted.

`inventory.unmatched_compile_count` identifies C# source files outside explicit project compile lists. `inventory.unmatched_compile_files` lists their identifiers except in aggregate and summary reports. Review these files before you compare inventory totals with structural analysis. A project file is evidence of build intent, not the result of a build.

## What the tree is made of

`inventory.application_targets` lists what the tree builds, by kind: Android, iOS, macOS, Windows and cross-platform desktop applications, browser extensions, command line tools, web applications, web services and Workers that only mail, a queue or a cron starts. Every kind is present, so zero `files` means it was looked for and not found. `without_backend_files` counts pages with no server of their own, and `possible_files` counts the desktop folders that Flutter generates and nothing in the tree builds. The evidence is a manifest, a project file or an entry point, never a name or a guess about a library. Android API levels from a manifest without Gradle and Apple deployment targets are in `versions`. The rules are in `src/extractors/targets/`.

`inventory.roles` splits the lines of the inventory into `product`, `test`, `tooling`, `generated` and `content`, by path convention only. A file no rule names is `product`, and so is a program in `scripts` or `tools` when the tree has no other program. Prose, SVG, and data files under content, docs and locale directories are `content`. The rules are in `src/extractors/role.rs`. The same role is on every record of `inventory.files`, `metrics.functions` and `metrics.types`, and `metrics.languages` splits its distributions by it under `roles`, so test code can be told from product code at every privacy level.

`inventory.components` counts the code inside Vue, Svelte, Astro and HTML files, and the markup lines that no extractor analyzes. `ecosystems.machine_learning` counts model files by format, without reading them, and names training and inference frameworks. `inventory.domain_files` counts drawings, maps, medical scans, sound and 3D files, and `inventory.content_locales` counts the languages of the content and the interface texts.

`tests.test_files_without_tests` counts files in test locations with no recognized test function. `tests.conditional_skips` and `tests.conditionally_skipped_tests` count tests whose running depends on a condition; they are not in `tests.skipped_tests`.

## Usage

```sh
codecensus scan <path>... --out <dir>   # writes <dir>/codecensus-report.json and codecensus-report.html
                                        # --privacy hashed (default) | aggregate | plain
                                        # plain also needs --confirm-plain
                                        # --max-file-size <BYTES> (default 2097152)
                                        # --include <GLOB> / --exclude <GLOB> (repeatable)
                                        # --threads <N> (default: one per core)
                                        # --per-root: one report per root in <dir>/root-N/
                                        # --summary-json: print one JSON summary object on stdout
                                        # --author-alias <FILE>: mailmap-format author mappings for repositories without .mailmap
codecensus schema                       # prints the Report's JSON Schema
codecensus version                      # prints collector and schema versions (also --version, -V)
```

Scripts and AI agents: see [Drive codecensus from a script or an agent](docs/automation.md) for the summary object, exit codes and where to find what each Report field means.

Several roots give one combined report by default. With `--per-root`, each root gets its own report and HTML in `<dir>/root-1/`, `<dir>/root-2/` and so on, so a root's real name never appears in the output paths. Only `--privacy plain` names the directories after the roots.

`--include` and `--exclude` take gitignore-style globs, matched against the path relative to each root (`*.min.js`, `vendor/`, `src/**/gen`). With `--include`, a file that matches none is excluded. Excluded files are listed in `coverage` as `skipped` with reason `excluded`, are never read, get no `git.files` record, and do not make the scan partial.

Progress goes to stderr about once a second as `progress: <done>/<total> files scanned`. It never names a file or root.

### HTML report

`codecensus-report.html` is written next to the JSON. It is one self-contained file: inline CSS and JS, the Report's JSON embedded as data, no network requests, so it opens offline and prints. A generic renderer walks the JSON, so a new Report section appears with no HTML change. Section names with no translation show as they are in the JSON. Labels are Japanese or English, chosen from the browser language, with a toggle. A banner at the top shows the privacy level of the scan. Tables show the first 500 rows with a button for the rest. See `docs/benchmark.md` for performance.

### Exit codes

| Code | Meaning |
| ---- | ------- |
| 0 | Scan complete, full coverage. Binary, minified and symlinked files are skipped by design and do not count against coverage. A failed or oversized file that is vendored, generated or ignored by git is recorded and does not count either. |
| 1 | Failure. No report is written. |
| 2 | Usage error (bad flags). |
| 3 | Report written, partial coverage: a first-party file that git does not ignore failed to read, or is text over `--max-file-size`, or a directory was unreadable. `coverage.incomplete_by_extension` counts those files by extension. With `--per-root`, any root being partial gives 3. |

## What the scan records per file

One walker lists every file once (parallel, never follows symlinks, skips `.git` and the `--out` directory, lists `.gitignore`d files without reading them). Each file is classified, then every extractor that wants it reads it:

- Encoding (`utf8`, `utf8_bom`, `shift_jis`, `euc_jp`, `utf16_le`, `utf16_be`, `unknown`) and line endings (`lf`, `crlf`, `cr`, `mixed`, `no_break`). Non-UTF-8 text is transcoded to UTF-8 before extractors see it.
- Skipped with a reason, never fatal: `binary`, `oversized`, `minified`, `symlink`, `special`, `gitignored`, `nested_repository`. Only the repository's own files are measured; the rest are listed and sized but never read, so they add no lines, tokens, metrics, clones or secrets:
  - A file that a `.gitignore` inside the root or the root repository's `.git/info/exclude` matches (build output, installed `node_modules`, local copies of the tree such as `.claude/worktrees`) is `gitignored`, unless the git index holds it. Git keeps tracking such a file, so it is read like any other and counted in `coverage.tracked_ignored_files`. The index comes from the repository at the root or, when the root lies below one, from the repository above it. It is read with `--no-git` too, because it decides what is measured.
  - A directory with its own `.git` that the repository around it neither tracks nor names as a submodule is a clone of another project: its files are `nested_repository`, no section but `coverage` and `inventory` lists or counts them, and `coverage.nested_repositories` counts the clones (`ignored_nested_repositories` those that a `.gitignore` matches). A root with no `.git` of its own is a folder of projects, and each one directly inside it is scanned.
  - A checked-out submodule is read as part of the repository. `coverage.submodules` counts the submodules and `coverage.submodules_missing` the ones that are not checked out. A submodule path that is a symbolic link counts as missing, since the scan follows no link.
- A file over `--max-file-size` is `binary` when its first 8 KiB are, else `oversized`. A file is `minified` when it averages over 200 characters a line, not counting long lines of prose; prose, SQL, JSON and settings files are never `minified`. A minified first-party file is still searched for secrets.
- Origin: `first_party`, `generated` (header marker, HTML `<meta name="generator">` with content, generator file name or output directory) or `vendored` (`node_modules`, `vendor`, `third_party`, committed `*.min.js`). Only first-party files count in `inventory.totals`; the others have their own buckets.
- Kind: every recognized language is `programming`, `markup`, `data` or `prose`, after GitHub Linguist's language types (the table is `src/engine/language_kind.rs`; a test fails when a tokei upgrade adds a language it lacks). `inventory.totals` sums all of them, so its `code` includes JSON and YAML lines and its `comments` includes Markdown text. `inventory.kinds` splits the same counts by kind: use `kinds.programming` as lines of code. SQL counts as `programming`, since stored procedures and triggers are maintained logic; GraphQL is `data`. Razor and Blade views are `programming`, like ASP.NET pages.
- `coverage` counts every file once as `parsed`, `counted_only`, `skipped` (by reason) or `failed` (by error type), and tallies files with no recognized language by extension. Only well-known extensions are named; any other appears as `<other>`.

## Metrics and tokens

`metrics` holds raw per-function and per-type numbers for Java, C#, JavaScript, JSX, TypeScript, TSX, PHP, Dart, Rust, Python and Swift, plus the code inside Vue, Svelte and Astro components and first-party HTML (length, parameters, cyclomatic and cognitive complexity, nesting depth, Halstead base counts, method and field counts), plus distributions per language. `tokens` holds `o200k_base` token counts (an approximation: models differ), characters and bytes for every readable text file. Neither section holds a threshold, score or label. The metrics are computed in `src/extractors/metrics/` on `tree-sitter`; a language is one `Syntax` implementation (see `java.rs`) and one line in `syntax_for`. The definitions every language shares are in the module docs of `measure.rs`. Each language file documents its counting policy: what is a function (lambdas, local functions, accessors, anonymous callbacks, React components), what is a type, and what each count includes. TypeScript `.d.ts` declaration files hold no bodies and are left out of metrics; they still count in inventory and tokens.

The condition of an `if`, `else if`, loop or `switch` is scored at the nesting level outside that statement, so `if (a ? x : y)` costs 2.
Every extractor that reads JavaScript and TypeScript reads the same regions of a component file (`src/extractors/component.rs`). Vue and Svelte give their top-level script blocks; HTML gives executable inline scripts outside comments and inert content; Astro gives its frontmatter, its scripts and the `{...}` expressions of its markup that the TSX grammar can read. Scripts with an external `src`, JSON, import maps, unsupported `lang` attributes, Vue and Svelte template expressions, styles and text content are not code metrics. Each block uses the original file identifier and line positions. Generated HTML with an explicit generator meta tag stays in `inventory.generated` and does not enter first-party function metrics. For `touchpoints`, a `<script>` in any of these files is page code, never server code, and Astro frontmatter and expressions are server code.


Razor (`.cshtml`, `.razor`) and ASP.NET (`.aspx`) markup is not parsed. Those files are recorded in `coverage` as `counted_only`. Their `.cs` code-behind files are parsed like any other C#. A file the parser cannot read cleanly still gets numbers for what parsed and is listed in `coverage.files_with_syntax_errors`. Legacy non-SDK C# projects with an explicit, unconditional and complete `<Compile Include>` list separate out-of-scope source files into `inventory.unmatched_compile_count` and `inventory.unmatched_compile_files`. Those files stay in inventory totals but are excluded from active function and clone measurements. This is source classification, not a build.

PHP is parsed with the grammar that reads a file as HTML text with `<?php ... ?>` islands, so PHP 5 templates and modern classes both parse. HTML text is not code: it adds nothing to the complexity counts or to Halstead. Code outside a function, which is most of a procedural PHP 5 page, is not measured. Blade (`.blade.php`) is counted only, like Razor.

Dart and Flutter are read with `tree-sitter-dart`. Flutter code is Dart: a widget is a class and `build` is a method, and nothing is Flutter specific. Accessors are functions of kind `accessor`, constructors (named and factory) are functions, mixins and extensions are types, and a `part` file is measured as a file of its own. `src/extractors/metrics/dart.rs` states the counting policy.

Rust is read with `tree-sitter-rust`. Every `fn` is a function, a method when it is in an `impl` or a `trait`, and a closure counts toward the function around it, as a Java lambda does. A `match` arm, a `?`, a loop, an `if` and `&&` or `||` each add to cyclomatic complexity. `struct`, `union`, `enum` and `trait` are types, and the methods of an `impl` are added to the type of that name in the same file. A macro call's arguments are not parsed by the grammar, so what is written inside one is not scored. `src/extractors/metrics/rust.rs` states the counting policy. Tests (`#[test]`, `#[tokio::test]`, `rstest`, `#[cfg(test)]` modules, `tests/`), assertion macros, `mockall` and `insta` are read in `src/extractors/testing/rust.rs`. Rust has its own clone pool and its own `ecosystems.rust` section (tokio, actix-web, axum, Rocket, warp, serde, clap, Tauri, Bevy and wasm-bindgen by `use` path and `Cargo.toml`, with counts of `unsafe` blocks and items, `unwrap` and `expect`).

Python is read with `tree-sitter-python`. Every `def` is a function: a method of a class is a method, `__init__` is a constructor, a `@property` getter, setter or deleter is an accessor, and a lambda is a function nested one level inside its enclosing code. Classes are types, and a nested function or class is named `Outer.inner`. Decision points are `if`, `elif`, `for`, `while`, `except`, `case` other than `_`, `and`, `or`, conditional expressions and each `for` or `if` clause of a comprehension. The grammar also accepts Python 2 syntax, and tree-sitter-python limits indentation nesting to about 510 levels (a deeper file is a file with syntax errors, counted as such). `src/extractors/metrics/python.rs` states the counting policy.

Swift is read with `tree-sitter-swift`. Every `func` is a function (a method inside a type body), `init` is a constructor, `deinit` a method, a computed property getter, setter, `willSet`, `didSet` and `subscript` accessor is an accessor, and a closure nests inside its function. Signatures are `name(labels)`, such as `add(_:to:)`. Classes, structs, enums, protocols, extensions and actors are types. Decision points are `if`, `guard`, `for`, `while`, `repeat`, `case` other than `default`, `catch`, `??`, `&&`, `||` and the ternary. `Package.swift` is read as text and never run: dependencies are named in clear only when their GitHub `owner/repo` is in the embedded catalog of well-known packages, and are hashed otherwise; no URL or host is ever kept. `src/extractors/metrics/swift.rs` states the counting policy.

## Security and release trust

[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/cis-gk-dev/codecensus/badge)](https://scorecard.dev/viewer/?uri=github.com/cis-gk-dev/codecensus)

See [Verify before you run](docs/verify-before-you-run.md) for checksum, build
attestation, and signature checks. See the [security policy](SECURITY.md) to
report an issue privately. The [code signing policy](docs/code-signing-policy.md)
says which Windows binaries are signed and who approves them. Free code signing
provided by [SignPath.io](https://about.signpath.io/), certificate by
[SignPath Foundation](https://signpath.org/). Code scanning results are available in the
[repository Security tab](https://github.com/cis-gk-dev/codecensus/security).

## Download and verify a release

Choose an archive from [GitHub Releases](../../releases). Windows binaries
are signed through SignPath Foundation once signing is switched on; see the
[code signing policy](docs/code-signing-policy.md). macOS binaries are not
signed (see [the macOS bundle notes](docs/desktop-macos-bundle.md)). The
Windows archive is a ZIP file. Unpack it and run `codecensus.exe` as a standard
user.

| System | Target |
| --- | --- |
| Windows x64 | `x86_64-pc-windows-msvc` |
| macOS Apple silicon | `aarch64-apple-darwin` |
| macOS Intel | `x86_64-apple-darwin` |
| Linux x64 | `x86_64-unknown-linux-musl` |

Download the matching `.sha256` file. Put it in the same directory as the
archive. On Linux, run `sha256sum -c <archive>.sha256` with the actual checksum
file name. On macOS, use `shasum -a 256 -c <archive>.sha256`. On Windows, use
`Get-FileHash -Algorithm SHA256 <archive>` in PowerShell. Compare the resulting
hash with the hash in the checksum file.

Use `codecensus.cdx.json` to inspect the CycloneDX software bill of materials.
Use `build-provenance.json` to find the commit, workflow run, and artifact
hashes. Public releases include GitHub build attestations and keyless Sigstore
signatures. See the verification guide for the expected signer.

## Run in isolation

The collector reads source files as data. It never runs the code it scans.
It needs no network access. Use a separate, empty output directory for
reports. Inspect the report before you share it.

For Docker, download and unpack the Linux x64 archive before the scan. Put
the executable in the current directory as `codecensus`. Set `input` to the
absolute path of the source tree. Use a local copy of the `busybox:1.37` image.

```sh
input=/absolute/path/to/source
mkdir report
docker run --rm --pull never --network none --platform linux/amd64 \
  --read-only --user "$(id -u):$(id -g)" \
  --mount "type=bind,src=$PWD/codecensus,dst=/codecensus,readonly" \
  --mount "type=bind,src=$input,dst=/input,readonly" \
  --mount "type=bind,src=$PWD/report,dst=/out" \
  busybox:1.37 /codecensus scan /input --out /out
```

For a virtual machine, copy the archive and the scan input into the guest.
Disconnect the guest network adapter. Mount the scan input read-only and
write the reports to a separate directory in the guest.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Tests run the real binary against the fixture repositories in `fixtures/` and snapshot the Report with `insta` (`cargo insta review` to accept changes). Every Report is validated against `schema/codecensus-report.schema.json`, which is generated from the types in `src/report.rs`. After changing those types, regenerate it:

```sh
cargo run -q -- schema > schema/codecensus-report.schema.json
```

To add an extractor, implement `Extractor` (`src/extract.rs`) in `src/extractors/` and register it in `extractors::registry()`. The engine (`src/engine/`) walks the roots once and gives each extractor a `FileInput` per file; the extractor returns a small partial per file and folds the partials, in a fixed file order, into its Report section in `finish`.

## Privacy and identifiers

Extractors get no paths. A `FileInput` carries an `Ident` (`None` in `aggregate`) and name predicates such as `has_name("pom.xml")`, and nothing that lets the extractor read a name back. Every identifier in the Report has type `Ident` (`src/engine/privacy.rs`), which only the engine's privacy layer can construct, and `FileInput` can be built only inside the engine. Report keys that group files (`LanguageKey`, `Encoding`, `ExtensionToken`, ...) hold no free strings: each is a field-less enum or keeps its payload private to the engine (`ExtensionToken` holds an index into a fixed list). `tests/boundary.rs` fails if extractor source imports `std::fs`, `std::path` or the engine. The `Ident` is:

- `hashed` (default): a truncated HMAC-SHA256 under a random per-scan salt that is never written anywhere.
- `aggregate`: `None`. Emit distributions and totals only, and build per-entity records only from a `Some`.
- `plain`: the path relative to the scan root. The CLI refuses it without `--confirm-plain`.

Types and functions inside a file get their identifier from `FileInput::entity_id(kind, qualified_local_name)`. The engine mints it with the same salt (`plain` reads `path#function:Outer.method(int)`), so a class or method name never appears in `hashed` output, and it is `None` in `aggregate`.

The level is recorded in `meta.privacy`. `--fixed-salt` (hidden) exists for tests only.

### Secrets context

`secrets` counts likely secrets by kind, with no value, path or location kept. A count of zero means that no known pattern matched, not that there is no secret. `secrets.tracking` splits those matches by whether each walked path is present in the root repository's `HEAD` tree (`present_at_head`, `absent_at_head` or `unknown`). This is path membership only, never proof that a secret value was committed or distributed. Each finding also adds context counts: `path_classes` (`test`, `fixture`, `example`, `config`, `source`), `entropy` (`low`, `medium`, `high` Shannon bits per character of the value), `placeholders` (findings whose value looks like a placeholder such as `changeme`, `xxx`, `<token>` or `${VAR}`), and `rules` (`builtin_<kind>` for the built-in detectors and the rule id of the imported gitleaks default rule set, vendored under `third_party/gitleaks/v8.30.1/` at release v8.30.1, MIT). The gitleaks rules run per line after the built-in detectors on text those did not claim, with their own keywords, entropy thresholds, capture groups and allowlists; the few rule regexes that the Rust regex engine does not accept are skipped. In `plain` privacy only, `secrets.findings` and `touchpoints.findings` list each finding with its file and 1-based line range (`line_start`, `line_end`); `hashed` and `aggregate` leave those arrays out.

`secrets.history` says what git history holds and the scanned files no longer do. The history walk runs the same rules over the versions of first-party text files that commits reachable from `HEAD` added, changed or removed, deleted files included. It counts distinct values by kind (`kinds`) and by the kind of path (`path_classes`), with placeholders apart; the same value in many commits counts once, and only a hash of it under a random key is held while the scan runs. `scanned` is false with `--no-git` or without a readable repository; a repository with SHA-256 object ids or reftable ref storage is not readable (`coverage.git.status` is `unreadable`). `commits_unreadable` counts the commits whose changes are unknown because an object is missing, as in a clone without trees. The search skips text versions over 1 MiB (`blobs_skipped`) and ends after 512 MiB of file versions or a quarter of `--git-timeout` (`stopped`). Other branches are not searched.

### Scanned commit

`meta.source` records which commit the scan read, from the first scan root that holds a repository: `head` (`HEAD`'s commit id, full in `plain`, salted HMAC in `hashed`, absent in `aggregate`), `head_time` (author date, RFC 3339 UTC), `dirty` (the index or working tree differs from `HEAD`, including untracked files git does not ignore), and `commits_behind_upstream` (how many commits the branch's remote-tracking ref has that `HEAD` does not, absent when there is no upstream ref or the count needs history that is not in the clone). `mainline` compares `HEAD` with the remote's default branch (`refs/remotes/<remote>/HEAD`, else `main` or `master` there): `status` is `compared`, `no_remote_default`, `limit_hit` or `history_incomplete` (a shallow clone or an unreadable commit cuts the history of either), and only `compared` comes with the commit counts `ahead` and `behind`. `default_branch` says how the branch was found: `remote_head`, or `guessed_from_name` when only a `main` or `master` was there, which may be stale. A `behind` above zero is work that the scan did not see. No branch name is recorded. Both come from local config and refs only; the scan never fetches. `--no-git` and a root with no repository leave `meta.source` out.

### Author identities

Before a commit author is hashed, a `.mailmap` at the root of the scanned repository is applied to the commit's name and email, in the format git uses (`Proper Name <proper@example.com> Commit Name <commit@example.com>`; a single `<proper@example.com> <commit@example.com>` maps the email only, and one `Proper Name <email>` renames commits with that email). `--author-alias <FILE>` takes a file in the same format for repositories that have no `.mailmap` of their own; a repository's own `.mailmap` wins when both exist. `git.authors.count` and each file's `distinct_authors` count the merged identities, and `git.authors.raw_count` and `raw_distinct_authors` count the author identities before mapping. No author name, email or mailmap line is written to the Report.

### Public coordinates

A dependency coordinate is named in clear only when the exact `(group, artifact)` pair is a row of the embedded catalog (`src/engine/catalog.rs`, a sorted data table covering the common public Maven artifacts); Gradle plugin ids and groupless jar names match an exact id list. A public-looking group does not vouch for anything: `org.apache.acmecorp:x`, `org.springframework.boot:acme-starter` and the plugin id `org.apache.acmecorp.conventions` are all treated as internal. The clear text is the catalog row's own string, never the extractor's input, so `Scan::coordinate` cannot be made to print arbitrary text. Everything else is a salted `Ident` in `hashed` and only counted in `aggregate`. To make a public artifact visible, add its row to the catalog in sorted position (a unit test checks order and duplicates).

NuGet, npm, Packagist, pub and crates.io work the same way, with their own tables in `src/engine/catalog_pkg.rs`: a NuGet id (matched without regard to case), an npm name (scoped names included, `@babel/core` but not `@babel/acme-internal`) and a Packagist `vendor/name`. A scope, vendor or prefix vouches for nothing. A groupless jar is matched against the jar list only, so `core-1.0.jar` is not the public artifact `core`.

A second set of lists holds the package names that public security advisories name (`third_party/osv/`, about 12,500 names from the OSV database, embedded with `src/engine/catalog_advisory.rs`). The match rules are the same. A name in a public advisory is public knowledge, and it is the only name a vulnerability check needs, so a `hashed` report supports the same check as a `plain` one. The name of a package that is itself malware is left out, because those often copy a company's internal package. `dependencies.public_catalog` gives the date and size of the lists, and `dependencies.summary.locked_naming` counts why each locked package is or is not named. `not_public` and `not_listed` do not mean private: most of those are ordinary public packages that no list has. `scripts/osv_names.py` writes the lists from OSV dumps on disk.

### Manifests of .NET, npm, composer, pub and Cargo

`src/extractors/manifests/` reads, without running anything: SDK-style and legacy `.csproj`/`.vbproj`/`.fsproj` (`PackageReference`, `ProjectReference`, target frameworks), `.sln`/`.slnx`, `Directory.Build.props`, `Directory.Packages.props` (central package versions), `packages.config` and `nuget.config`; `package.json` (all four dependency kinds, `engines`, `packageManager`, `volta`, `workspaces`), `.npmrc`, `.yarnrc.yml` and `pnpm-workspace.yaml`; `composer.json` (`require`, `require-dev`, the `php` constraint, `repositories`); `pubspec.yaml` (the project, the Dart SDK and Flutter constraints as runtime targets, `dependencies`, `dev_dependencies` and `dependency_overrides`; a git, path or custom-hosted dependency is `external` or `local` and never named); `pyproject.toml` (PEP 621, `dependency-groups`, Poetry, `build-system`, uv sources and indexes), `requirements*.txt` (scoped by file name, with `-e`, URL and index lines), `setup.cfg` and `Pipfile`, with `requires-python` as a runtime target, names normalized by PEP 503 and versions read as PEP 440 specifiers; `Cargo.toml` (the package, `dependencies`, `dev-dependencies` and `build-dependencies` at the top and under `[target.*]`, `[workspace.dependencies]` as managed versions that a member takes with `name.workspace = true`, `workspace.members`, the `edition` as a source runtime target and `rust-version` as a toolchain constraint; a `path` dependency is `local`, a `git` one or one on a registry that is not crates.io is `external`, and neither is looked up in the catalog; a dependency's `features` are counted, never named). Lockfiles (npm and `npm-shrinkwrap.json`, Bun's text `bun.lock`, Yarn 1 and Berry, pnpm, composer, `pubspec.lock`, `Cargo.lock`, `poetry.lock`, `uv.lock`, `Pipfile.lock`, `Package.resolved`, `gradle.lockfile`, `packages.lock.json` and `requirements*.lock`) and committed `.dll` files are counted. `summary.lockfile_results` says how many of them gave versions, gave none, were malformed, were not read or are ignored by git. Each lockfile is also read for `locked_packages`: the package URL (`pkg:npm/lodash`, `pkg:maven/group/artifact`, `pkg:composer/vendor/name`, ...), the resolved version, `direct` (the version a project resolves to, true) or transitive, `dev` (only development needs it) where the lockfile tells, and `source` when it is git, a URL, a path or another registry. Legacy `packages.config` entries also become `locked_packages` with kind `packages_config`, NuGet purls and exact literal versions. They are manifest declarations, not lockfile records: `packages_config` is omitted from `summary.lockfiles`, and its flat list does not establish dependency depth. A public registry package (an exact catalog row) is named in clear in its purl; private, workspace, path and git packages are salted identifiers in `hashed` and named only in `plain`, and `aggregate` lists only the public ones. Resource names, integrity hashes and other lockfile fields are never read, and a version that does not parse as a `Version` is left out and counted as `version_unreadable`. Runtime and tool versions also come from version files (`.nvmrc`, `.tool-versions`, `mise.toml`, `.fvmrc`, `global.json`, `rust-toolchain.toml` and the like), Gradle and Maven wrappers, the deployment targets of an Xcode project, and the setup steps of GitHub Actions workflows (`runtimes`, kinds `version_file` and `ci_setup`).

`touchpoints.providers` records recognized hosted services by SDK, package or exact API host (AI, vector stores, chat, analytics, error reporting, payments, mail and SMS, authentication, SaaS data, crawling and more), and `providers_by_category` counts them by kind. `providers` is what the product uses; `providers_by_role` also has what only tests, tooling or documentation use. A vendor name in a comment, in prose or in a plain string is not evidence. What no table names is still counted: `external_hosts` (recognized, unrecognized and the product's own), `runtime_dependencies` (classified and unclassified) and `environment_variables` are numbers, and only `plain` lists the unrecognized hosts. `storage`, `cloudflare_bindings`, `http_surface`, `devices`, `web_scraping`, `outbound_webhooks` and `session_replay` have their own fields. `infra.migration_tools` names the tools that change a database, and `infra.ops.migrations` counts the scripts that alter, drop or write rows. `touchpoints.browser_automation` keeps Playwright, Puppeteer, Selenium, WebdriverIO, Cypress, Nightwatch and Stagehand separate from external services. Cloudflare configuration and Wrangler/Durable Objects evidence, Windows executable, library and installer project declarations, installer artifacts, and `infra.node_versions` Docker and version-file observations are file facts. They do not prove a live deployment or a successful build. See the schema descriptions for exact detection rules.


A version constraint is free text and never reaches the Report. `Spec::parse` (`src/engine/ranges.rs`) reads npm, composer, NuGet, pub and Cargo constraints (a bare Cargo version is a caret requirement) (`^`, `~`, `>=`, x-ranges, `||`, hyphen ranges, NuGet intervals and floating versions) into one version (`literal`), or `range` with numeric `min` and `max` bounds (the hull over `||`; an exclusive lower bound is reported as written), or `local` (`workspace:`, `file:`, `link:`) or `external` (a URL or git source) with no number, or `unresolved`. A repository or registry URL reduces to a closed `RegistryKind` (`nuget`, `npmjs`, `github_packages`, `packagist`, `pub_dev`, `crates_io`, `vcs`, `local`, `custom`) and the host is dropped.

### Threat model for extractor code

The type system makes it impossible for extractor code to emit raw path or name text through the Report types, by accident or through any safe public constructor. Out of scope, and left to code review: deliberately encoding data into numeric fields, `unsafe` code (forbidden in extractors), and reflection-like tricks. See the module doc of `src/extract.rs`.

## Dependency graph

`graph` holds the dependency graph per language. Nodes are files, types, packages and external dependency targets. Edges are `import`, `extends`, `implements` and `injects` (injection declared by annotation, such as `@Autowired` or `@Inject`), each with a resolution status: `internal` (declared in the scan), `external` (its package is not declared in the scan) or `unresolved` (not found). Resolution is best-effort and syntax-based, by package and type name. In `aggregate` the section holds summary statistics only: counts by kind and status, in and out degree, and strongly connected components, at file and package level. `hashed` and `plain` add the node and edge lists. Java, C#, JavaScript/TypeScript (one language: modules import across them), PHP, Dart, Rust, Python and Swift are implemented in `java.rs`, `csharp.rs`, `js.rs` (with `js_config.rs` for `tsconfig.json`, `jsconfig.json` and `package.json` aliases), `php.rs` and `dart.rs` (`import`, `export`, `part` and `part of`, and `package:` URIs resolved against the `name` and `lib/` of the scan's `pubspec.yaml` files) `python.rs` (dotted modules and relative imports, resolved through the `__init__.py` package chain and the `src/` layout; a name that is not in the scan is external, or unresolved when its top-level name is a package of the scan) and `rust.rs` (`mod` declarations and `use` paths resolved through the module tree of each crate, from `lib.rs` or `main.rs`, with `crate::`, `self::` and `super::`; a crate that a `Cargo.toml` of the scan defines is `internal` and any other crate is `external`) in `src/extractors/graph/`, whose module docs state what is read and how a name resolves. Imports of files (JavaScript modules, PHP `include`) resolve through the engine and never from a path an extractor can read; a non-literal `require`, `import()` or `include` is `unresolved`, never evaluated. External targets are identifiers in `hashed`, never package names. A language is one `Language` implementation and one line in `language_for`.
