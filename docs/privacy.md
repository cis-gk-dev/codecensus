# Privacy and identifiers

This page describes what each privacy level writes, and how the code keeps names out of a report.

## Identifiers

Extractors get no paths. A `FileInput` carries an `Ident` (`None` in `aggregate`) and name predicates such as `has_name("pom.xml")`, and nothing that lets the extractor read a name back. Every identifier in the Report has type `Ident` (`src/engine/privacy.rs`), which only the engine's privacy layer can construct, and `FileInput` can be built only inside the engine. Report keys that group files (`LanguageKey`, `Encoding`, `ExtensionToken`, ...) hold no free strings: each is a field-less enum or keeps its payload private to the engine (`ExtensionToken` holds an index into a fixed list). `tests/boundary.rs` fails if extractor source imports `std::fs`, `std::path` or the engine. The `Ident` is:

- `hashed` (default): a truncated HMAC-SHA256 under a random per-scan salt that is never written anywhere.
- `aggregate`: `None`. Emit distributions and totals only, and build per-entity records only from a `Some`.
- `plain`: the path relative to the scan root. The CLI refuses it without `--confirm-plain`.

Types and functions inside a file get their identifier from `FileInput::entity_id(kind, qualified_local_name)`. The engine mints it with the same salt (`plain` reads `path#function:Outer.method(int)`), so a class or method name never appears in `hashed` output, and it is `None` in `aggregate`.

The level is recorded in `meta.privacy`. `--fixed-salt` (hidden) exists for tests only.

## Public package names

A dependency coordinate is named in clear only when the exact `(group, artifact)` pair is a row of the embedded catalog (`src/engine/catalog.rs`, a sorted data table covering the common public Maven artifacts); Gradle plugin ids and groupless jar names match an exact id list. A public-looking group does not vouch for anything: `org.apache.acmecorp:x`, `org.springframework.boot:acme-starter` and the plugin id `org.apache.acmecorp.conventions` are all treated as internal. The clear text is the catalog row's own string, never the extractor's input, so `Scan::coordinate` cannot be made to print arbitrary text. Everything else is a salted `Ident` in `hashed` and only counted in `aggregate`. To make a public artifact visible, add its row to the catalog in sorted position (a unit test checks order and duplicates).

NuGet, npm, Packagist, pub and crates.io work the same way, with their own tables in `src/engine/catalog_pkg.rs`: a NuGet id (matched without regard to case), an npm name (scoped names included, `@babel/core` but not `@babel/acme-internal`) and a Packagist `vendor/name`. A scope, vendor or prefix vouches for nothing. A groupless jar is matched against the jar list only, so `core-1.0.jar` is not the public artifact `core`.

A second set of lists holds the package names that public security advisories name (`third_party/osv/`, about 12,500 names from the OSV database, embedded with `src/engine/catalog_advisory.rs`). The match rules are the same. A name in a public advisory is public knowledge, and it is the only name a vulnerability check needs, so a `hashed` report supports the same check as a `plain` one. The name of a package that is itself malware is left out, because those often copy a company's internal package. `dependencies.public_catalog` gives the date and size of the lists, and `dependencies.summary.locked_naming` counts why each locked package is or is not named. `not_public` and `not_listed` do not mean private: most of those are ordinary public packages that no list has. `scripts/osv_names.py` writes the lists from OSV dumps on disk.

## Threat model for extractor code

The type system makes it impossible for extractor code to emit raw path or name text through the Report types, by accident or through any safe public constructor. Out of scope, and left to code review: deliberately encoding data into numeric fields, `unsafe` code (forbidden in extractors), and reflection-like tricks. See the module doc of `src/extract.rs`.
