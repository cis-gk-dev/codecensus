# Package names in public advisories (derived from OSV)

Source: the per-ecosystem dumps of https://osv.dev (`all.zip` of npm, PyPI,
NuGet, Maven, Packagist, Pub, crates.io and SwiftURL), OSV dump of 2026-12-21.
Files: `names/*.txt`, written by `scripts/osv_names.py`. One package name per
line, sorted, and nothing else from an advisory: no identifier, summary,
version or range.

The scanner embeds the lists. A dependency whose name is on one is public
knowledge, so a `hashed` report can name it and a reader can look its version
up in an advisory database. A name is left out when all its
advisories say that the package itself is malware (`MAL-`, or a malware record
of another database that covers every version), because those often copy a
company's internal package name. A real package that was hijacked for some
releases stays.

## Changes made

The names are extracted, merged over all records of an ecosystem, normalized
as the ecosystem compares them (PyPI by PEP 503, Packagist in lower case, Swift
as `owner/repository`), sorted and deduplicated.

## Licences and attribution

OSV aggregates databases that keep their own licences. The licences below are
the ones https://google.github.io/osv.dev/data/ states.

| Records | Database | Licence |
|---|---|---|
| `GHSA-` | GitHub Advisory Database, https://github.com/github/advisory-database | CC-BY 4.0 |
| `PYSEC-` | PyPI Advisory Database, https://github.com/pypa/advisory-database | CC-BY 4.0 |
| `RUSTSEC-` | RustSec Advisory Database, https://github.com/rustsec/advisory-db | CC0 1.0 |
| `DRUPAL-` | Drupal Advisory Database, https://github.com/DrupalSecurityTeam/drupal-advisory-database | MIT |
| `GRADLE-` | Gradle Advisory Database, https://github.com/gradle/advisory-database | Apache 2.0 |
| `OSV-` | OSS-Fuzz, https://github.com/google/oss-fuzz-vulns | CC-BY 4.0 |
| `EEF-` | Erlang Ecosystem Foundation CNA, https://cna.erlef.org/ | CC-BY 4.0 |
| `GSD-` | Global Security Database, https://github.com/cloudsecurityalliance/gsd-database | CC0 1.0 |

CC-BY 4.0: https://creativecommons.org/licenses/by/4.0/

Not settled: OSV states no licence for the aggregated dumps themselves. The
lists hold names only, which are facts and not text from an advisory. This is
an engineering reading, not legal advice.
