import re
from pathlib import Path


LATEST_RELEASE = 'href="https://github.com/cis-gk-dev/codecensus/releases/latest"'
RELEASE_VERSION = re.compile(r'(?<![0-9])v?[0-9]+\.[0-9]+\.[0-9]+(?![0-9])')
pages = (Path('site/download/index.html'), Path('site/ja/index.html'))
errors = []

for page in pages:
    source = page.read_text(encoding='utf-8')
    if LATEST_RELEASE not in source:
        errors.append(f'{page}: link to GitHub releases/latest for the current release.')
    for line_number, line in enumerate(source.splitlines(), start=1):
        if RELEASE_VERSION.search(line):
            errors.append(
                f'{page}:{line_number}: use the GitHub releases/latest link or '
                '&lt;version&gt; in asset names in place of a fixed version.'
            )

if errors:
    raise SystemExit('\n'.join(errors))
