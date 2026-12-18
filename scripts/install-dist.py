"""Install the pinned cargo-dist binary for a release workflow job."""

import hashlib
import os
from pathlib import Path
import shutil
import sys
from urllib.request import urlretrieve

VERSION = "0.34.0"
ARCHIVES = {
    "x86_64-unknown-linux-gnu": (
        "tar.xz", "7fee44ff3ff71ed0064b32d4ec62fee6b58bd37c5887b12a86aedddc5af0c7b5"
    ),
    "aarch64-apple-darwin": (
        "tar.xz", "d1eec30e63eed23e5a5bd48fe96eae314799811bffca254ec1d2264638ba1890"
    ),
    "x86_64-apple-darwin": (
        "tar.xz", "6aa89bb1e7c18f51ae8b148ce2fc6ab00ac46ed8173d4f2ed9afa12101218773"
    ),
    "x86_64-pc-windows-msvc": (
        "zip", "7bb53fbc998321f77a3bbb044084a52747c8ed041cf6d6a604802aa57b9c80c6"
    ),
}

target = sys.argv[1]
extension, expected = ARCHIVES[target]
name = f"cargo-dist-{target}"
root = Path(os.environ["RUNNER_TEMP"]) / "dist-install"
root.mkdir()
archive = root / f"{name}.{extension}"
urlretrieve(
    f"https://github.com/axodotdev/cargo-dist/releases/download/v{VERSION}/{archive.name}",
    archive,
)
with archive.open("rb") as downloaded:
    if hashlib.file_digest(downloaded, "sha256").hexdigest() != expected:
        sys.exit(f"Checksum mismatch for {archive.name}")
shutil.unpack_archive(archive, root)

binary = "dist.exe" if extension == "zip" else "dist"
(matches,) = root.rglob(binary)
with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as github_path:
    print(matches.parent, file=github_path)
