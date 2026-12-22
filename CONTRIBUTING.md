# Contribute to codecensus

## Report facts

Report counts, version facts, and graph relationships. Keep scores, grades,
thresholds, and estimates in the Analyzer.

## Add an extractor

Implement `Extractor` in `src/extractors/`. Register the extractor in
`src/extractors/mod.rs`. Read `FileInput` and return a typed partial for each
file. Use `finish` to combine the partials into a report section.

Use the engine to mint identifiers. Use the catalog for exact public
coordinates. Keep raw source text, names, paths, and secret values out of the
report. See [the extractor threat model](src/extract.rs).

Parse input as data. Keep the collector offline and read-only on the scan
input. Do not run scripts, tools, or programs from the scan input. Do not add
network-capable crates.

## Check a change

Run these commands before you open a pull request.

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked --no-fail-fast
cargo deny check
```

For extractor changes, run the binary on a fixture and inspect the report.
Use canary strings to check both `hashed` and `aggregate` output for leaks.
If the report changes, regenerate the schema and review the snapshot diffs.

```sh
cargo run -q -- schema > schema/codecensus-report.schema.json
INSTA_UPDATE=always cargo test --locked
```

## Test release packaging

Run the `Release` workflow manually on the release commit. It builds and tests
the four archives, then uploads them with the checksums, SBOM, and provenance
as one workflow artifact. In the `cis-gk-dev` organization repository, push a
`v*` tag that matches the Cargo package version to publish the release.
