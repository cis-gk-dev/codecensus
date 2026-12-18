# codecensus

Offline, open-source collector that extracts code and orchestration facts from a codebase, without sending source code anywhere.

See the spec in issue #1. Licensed under Apache-2.0.

## Usage

```sh
codecensus scan <path>... --out <dir>   # writes <dir>/codecensus-report.json
                                        # --privacy hashed (default) | aggregate | plain
                                        # plain also needs --confirm-plain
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

## Privacy and identifiers

Extractors must not emit paths or names themselves. Every identifier in the Report has type `Ident` (`src/privacy.rs`), which only the privacy layer can construct. Get one from the `Context`: `ctx.ident(path)` for a path under a scan root, `ctx.root_ident(i)` for a root. It returns:

- `hashed` (default): a truncated HMAC-SHA256 under a random per-scan salt that is never written anywhere.
- `aggregate`: `None`. Emit distributions and totals only, and build per-entity records only from a `Some`.
- `plain`: the path relative to the scan root. The CLI refuses it without `--confirm-plain`.

The level is recorded in `meta.privacy`. `--fixed-salt` (hidden) exists for tests only.
