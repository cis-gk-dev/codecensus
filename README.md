# codecensus

Offline, open-source collector that extracts code and orchestration facts from a codebase, without sending source code anywhere.

See the spec in issue #1. Licensed under Apache-2.0.

## Usage

```sh
codecensus scan <path>... --out <dir>   # writes <dir>/codecensus-report.json
codecensus schema                       # prints the Report's JSON Schema
codecensus version                      # prints collector and schema versions
```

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

To add an extractor, implement `Extractor` (`src/extract.rs`) and add it to `registry()`.
