//! Gives `codecensus.exe` a Windows version resource.
//!
//! SignPath Foundation requires every signed binary to carry the project's
//! product name and one product version (docs/code-signing-policy.md), and the
//! signing request checks them. The file and product versions come from this
//! crate's `version` in Cargo.toml, so the scanner reports the same version in
//! `codecensus version` and in the file's Details tab.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set("ProductName", "Codecensus");
    resource.set("OriginalFilename", "codecensus.exe");
    if let Err(error) = resource.compile_for("codecensus") {
        panic!("cannot embed the Windows version resource: {error}");
    }
}
