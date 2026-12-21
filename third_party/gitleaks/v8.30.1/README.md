# gitleaks default rules (vendored)

Source: https://github.com/gitleaks/gitleaks/releases/tag/v8.30.1
Files: `gitleaks.toml` (the default configuration, MIT) and `LICENSE`.
The collector parses the rule ids, regexes, entropy thresholds and keywords
from `gitleaks.toml` at scan start; it does not run the gitleaks binary.
