#![no_main]

mod support;

libfuzzer_sys::fuzz_target!(|input: &[u8]| {
    support::scan_file(
        &[
            "pom.xml",
            "package.json",
            "Cargo.toml",
            "build.gradle",
            "project.csproj",
        ],
        input,
    );
});
