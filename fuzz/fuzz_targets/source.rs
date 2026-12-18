#![no_main]

mod support;

libfuzzer_sys::fuzz_target!(|input: &[u8]| {
    support::scan_file(
        &[
            "Source.java",
            "source.ts",
            "source.cs",
            "source.php",
            "source.sql",
        ],
        input,
    );
});
