use std::{fs, sync::OnceLock};

use codecensus::{
    privacy::{Privacy, PrivacyLevel},
    report::FailureKind,
    scan::{scan, GitOptions, ScanOptions},
};

pub fn scan_file(names: &[&str], input: &[u8]) {
    static ROOT: OnceLock<tempfile::TempDir> = OnceLock::new();
    let root = ROOT.get_or_init(|| tempfile::tempdir().unwrap()).path();
    let (selector, contents) = input.split_first().unwrap_or((&0, &[]));
    let file = root.join(names[usize::from(*selector) % names.len()]);
    fs::write(&file, contents).unwrap();
    let report = scan(ScanOptions {
        roots: vec![root.to_path_buf()],
        out_dir: None,
        max_file_size: 64 * 1024,
        fixed_clock: None,
        privacy: Privacy::new(PrivacyLevel::Aggregate, false, None).unwrap(),
        git: GitOptions {
            enabled: false,
            ..GitOptions::default()
        },
        include: Vec::new(),
        exclude: Vec::new(),
        threads: None,
        progress: None,
    })
    .unwrap();
    fs::remove_file(file).unwrap();
    assert_eq!(report.coverage.files_total, 1);
    assert!(!report.coverage.failed.contains_key(&FailureKind::Internal));
}
