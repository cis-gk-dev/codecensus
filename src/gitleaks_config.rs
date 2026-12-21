//! Compile-time embed of the vendored gitleaks default rules (MIT, release
//! v8.30.1). The extractor reads the text through this helper so extractor
//! code never names a file of the build machine.

/// The vendored `third_party/gitleaks/v8.30.1/gitleaks.toml` text.
pub(crate) fn toml() -> &'static str {
    include_str!("../third_party/gitleaks/v8.30.1/gitleaks.toml")
}
