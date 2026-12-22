#!/usr/bin/env python3
"""Write the package names that public security advisories name.

Reads OSV dumps that are already on disk and writes one sorted name list per
ecosystem for the scanner to embed. It opens no network connection.

    python3 -I scripts/osv_names.py --out third_party/osv/<date>/names SOURCE...

A SOURCE is an ecosystem's published `all.zip` (one JSON record per member), a
JSON file that holds an array of records, or a directory of either. `<date>` is
the day the dumps were fetched. To move to a new date, also change the
`snapshot!` macro in `src/engine/catalog_advisory.rs` and the date in the
README beside the lists.

A name is left out when malware records (`MAL-`) are the only ones that name
it. Those names often copy a company's internal package on purpose, so one of
them in a report could reveal the internal package it copies.
"""

import argparse
import json
import re
import sys
import zipfile
from collections import Counter
from pathlib import Path


def pypi(name):
    return re.sub(r"[-_.]+", "-", name).strip("-").lower()


def swift(name):
    match = re.fullmatch(r"(?:https?://)?github\.com/([^/]+/[^/]+?)(?:\.git)?/?", name.lower())
    return match and match.group(1)


def same(name):
    return name


# File stem, spelling to store, and the form the scanner compares. The scanner
# searches each list in the order of the compared form.
ECOSYSTEMS = {
    "crates.io": ("crates_io", same, lambda n: n.lower().replace("_", "-")),
    "Maven": ("maven", same, same),
    "npm": ("npm", same, same),
    "NuGet": ("nuget", same, str.lower),
    "Packagist": ("packagist", str.lower, same),
    "Pub": ("pub", same, same),
    "PyPI": ("pypi", pypi, same),
    "SwiftURL": ("swift", swift, same),
}
PLAIN_NAME = re.compile(r"[A-Za-z0-9@][A-Za-z0-9._~/:@-]*")


def records(source):
    if source.is_dir():
        found = sorted(p for p in source.rglob("*") if p.suffix in (".json", ".zip"))
        if not found:
            sys.exit(f"no .json or .zip file in {source}")
        for path in found:
            yield from records(path)
    elif source.suffix == ".zip":
        with zipfile.ZipFile(source) as archive:
            for member in archive.namelist():
                if member.endswith(".json"):
                    yield json.loads(archive.read(member))
    else:
        data = json.loads(source.read_text(encoding="utf-8"))
        yield from data if isinstance(data, list) else [data]


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("sources", type=Path, nargs="+", metavar="SOURCE")
    args = parser.parse_args()

    spellings = {ecosystem: {} for ecosystem in ECOSYSTEMS}
    refused = Counter()
    for source in args.sources:
        for record in records(source):
            if record["id"].startswith("MAL-") or record.get("withdrawn"):
                continue
            for affected in record.get("affected") or []:
                package = affected.get("package") or {}
                # `Packagist:https://...` is Packagist with another registry.
                ecosystem = (package.get("ecosystem") or "").split(":")[0]
                if ecosystem not in ECOSYSTEMS or not package.get("name"):
                    continue
                _, stored, compared = ECOSYSTEMS[ecosystem]
                name = stored(package["name"].strip())
                if not name or not PLAIN_NAME.fullmatch(name):
                    refused[ecosystem] += 1
                    continue
                spellings[ecosystem].setdefault(compared(name), Counter())[name] += 1

    args.out.mkdir(parents=True, exist_ok=True)
    for ecosystem, names in spellings.items():
        if not names:
            sys.exit(f"no {ecosystem} name in the sources")
        stem = ECOSYSTEMS[ecosystem][0]
        # One row per compared form: the most used spelling, then the first.
        rows = [min(names[key].items(), key=lambda s: (-s[1], s[0]))[0] for key in sorted(names)]
        text = "".join(f"{row}\n" for row in rows)
        (args.out / f"{stem}.txt").write_text(text, encoding="ascii", newline="\n")
        print(f"{ecosystem}: {len(rows)} names, {len(text)} bytes, {refused[ecosystem]} refused")


if __name__ == "__main__":
    main()
