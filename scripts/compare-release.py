"""Compare release archives from two workflow builds of the same commit.

    compare-release.py FIRST REBUILD [PUBLISHED]

Each entry records original_sha256 (FIRST) and rebuild_sha256 (REBUILD), which
are what the comparison is about. When Windows signing is on, FIRST holds the
archives from before signing, and PUBLISHED holds the archives that get
published. An archive whose published hash differs from original_sha256 also
gets published_sha256, the hash users download, and unsigned_archive, the name
under which the compared archive is published next to it.
"""

import hashlib
import json
from pathlib import Path
import sys
import tarfile
import zipfile


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def files(path):
    hashes = {}
    if path.suffix == ".zip":
        with zipfile.ZipFile(path) as archive:
            for entry in archive.infolist():
                if not entry.is_dir():
                    with archive.open(entry) as file:
                        hashes[entry.filename] = hashlib.file_digest(file, "sha256").hexdigest()
    else:
        with tarfile.open(path) as archive:
            for entry in archive:
                if entry.isfile():
                    with archive.extractfile(entry) as file:
                        hashes[entry.name] = hashlib.file_digest(file, "sha256").hexdigest()
    return hashes


def archives(directory):
    result = {p.name: p for p in directory.iterdir() if p.name.endswith((".zip", ".tar.xz"))}
    if not result:
        sys.exit(f"No release archives in {directory}")
    return result


first, second, *rest = map(lambda arg: archives(Path(arg)), sys.argv[1:])
published = rest[0] if rest else {}
if first.keys() != second.keys():
    sys.exit(f"Builds produced different archive sets: {sorted(first)} and {sorted(second)}")

results = {}
for name in sorted(first):
    original, rebuilt = digest(first[name]), digest(second[name])
    entry = {"original_sha256": original, "rebuild_sha256": rebuilt}
    if original != rebuilt:
        before, after = files(first[name]), files(second[name])
        entry["changed_files"] = sorted(
            file for file in before.keys() | after.keys() if before.get(file) != after.get(file)
        )
    if name in published and digest(published[name]) != original:
        entry["published_sha256"] = digest(published[name])
        entry["unsigned_archive"] = name.removesuffix(".zip") + ".unsigned.zip"
    results[name] = entry
print(json.dumps(results, indent=2))
