"""Compare release archives from two workflow builds of the same commit."""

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


first, second = map(lambda arg: archives(Path(arg)), sys.argv[1:])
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
    results[name] = entry
print(json.dumps(results, indent=2))
