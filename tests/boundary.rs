//! The privacy boundary, checked in source.
//!
//! Rust module privacy already hides the engine, `Identifiers` and
//! `FileInput`'s fields from extractors. This test is the second lock: it
//! parses every Rust file under `src/extractors` (subdirectories included)
//! and fails when the code reaches a file system, path, process, network or
//! environment API, the engine, or the privacy constructors, or pulls a file
//! in at compile time. A raw path has no way in.
//!
//! The check works on the syntax tree, not on text, so imports are resolved
//! the way the compiler reads them: `use std::{fs as f}` is `std::fs`, and a
//! full path, a type, a macro argument and a glob import are all caught.

use std::fs;
use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::Visit;

/// Modules of `std` (and `core`/`alloc`) an extractor may not touch.
const FORBIDDEN_STD_MODULES: &[&str] = &["fs", "path", "process", "net", "env", "ffi", "os"];
/// Crates that walk or read the file system, or call the OS.
const FORBIDDEN_CRATES: &[&str] = &["ignore", "walkdir", "libc"];
/// Macros that read the build machine at compile time.
const FORBIDDEN_MACROS: &[&str] = &[
    "include_str",
    "include_bytes",
    "include",
    "env",
    "option_env",
];
const STD_ROOTS: &[&str] = &["std", "core", "alloc"];

/// The identifier as the compiler resolves it: `r#fs` names `fs`.
fn plain_ident(ident: &impl ToString) -> String {
    let text = ident.to_string();
    text.strip_prefix("r#").map(String::from).unwrap_or(text)
}

/// Why a path is forbidden, or `None`. Segments are already free of `r#`.
fn forbidden_path(segments: &[String]) -> Option<String> {
    let at = |i: usize| segments.get(i).map(String::as_str);
    if let (Some(root), Some(module)) = (at(0), at(1)) {
        if STD_ROOTS.contains(&root) && FORBIDDEN_STD_MODULES.contains(&module) {
            return Some(format!("`{root}::{module}`"));
        }
    }
    if let Some(root) = at(0) {
        if FORBIDDEN_CRATES.contains(&root) {
            return Some(format!("the `{root}` crate"));
        }
    }
    if segments.iter().any(|s| s == "engine") {
        return Some("the engine module".to_string());
    }
    if segments.iter().any(|s| s == "Identifiers") {
        return Some("`Identifiers`".to_string());
    }
    if segments.iter().any(|s| s == "Privacy") {
        return Some("`Privacy`, whose holder configures minting".to_string());
    }
    if segments
        .windows(2)
        .any(|w| matches!(w[0].as_str(), "crate" | "super" | "self") && w[1] == "scan")
    {
        return Some("`crate::scan`, which builds `Privacy` and runs the engine".to_string());
    }
    if segments
        .windows(2)
        .any(|w| w[0] == "tokei" && w[1] == "Languages")
    {
        return Some("`tokei::Languages`".to_string());
    }
    None
}

#[derive(Default)]
struct Checker {
    violations: Vec<String>,
}

impl Checker {
    fn path(&mut self, segments: &[String]) {
        let segments: Vec<String> = segments
            .iter()
            .map(|s| s.strip_prefix("r#").unwrap_or(s).to_string())
            .collect();
        let segments = &segments[..];
        if let Some(why) = forbidden_path(segments) {
            self.violations
                .push(format!("`{}` reaches {why}", segments.join("::")));
        }
    }

    /// Every full path a `use` tree names. Renames and groups do not hide the
    /// original path, and a glob of a whole root would let a bare `fs::read`
    /// through, so those roots may not be imported at all.
    fn use_tree(&mut self, prefix: &mut Vec<String>, tree: &syn::UseTree) {
        match tree {
            syn::UseTree::Path(p) => {
                prefix.push(plain_ident(&p.ident));
                self.use_tree(prefix, &p.tree);
                prefix.pop();
            }
            syn::UseTree::Name(n) => self.use_leaf(prefix, &n.ident),
            syn::UseTree::Rename(r) => self.use_leaf(prefix, &r.ident),
            syn::UseTree::Glob(_) => {
                if is_root(prefix) {
                    self.violations.push(format!(
                        "`use {}::*` could hide a forbidden module",
                        prefix.join("::")
                    ));
                }
                self.path(prefix);
            }
            syn::UseTree::Group(g) => {
                for item in &g.items {
                    self.use_tree(prefix, item);
                }
            }
        }
    }

    fn use_leaf(&mut self, prefix: &mut Vec<String>, ident: &syn::Ident) {
        prefix.push(plain_ident(ident));
        let leaf = if ident == "self" {
            &prefix[..prefix.len() - 1]
        } else {
            &prefix[..]
        };
        if is_root(leaf) {
            self.violations.push(format!(
                "importing `{}` itself lets an alias reach its modules",
                leaf.join("::")
            ));
        }
        let owned = prefix.clone();
        self.path(&owned);
        prefix.pop();
    }

    /// Macro arguments are tokens, not syntax. Read every `a::b::c` chain.
    fn tokens(&mut self, stream: TokenStream) {
        let mut chain: Vec<String> = Vec::new();
        let mut colons = 0;
        let flush = |this: &mut Self, chain: &mut Vec<String>| {
            if !chain.is_empty() {
                this.path(chain);
                chain.clear();
            }
        };
        for token in stream {
            match token {
                TokenTree::Ident(ident) => {
                    if colons != 2 {
                        flush(self, &mut chain);
                    }
                    colons = 0;
                    chain.push(plain_ident(&ident));
                }
                TokenTree::Punct(p) if p.as_char() == ':' => colons += 1,
                TokenTree::Group(group) => {
                    flush(self, &mut chain);
                    colons = 0;
                    self.tokens(group.stream());
                }
                _ => {
                    flush(self, &mut chain);
                    colons = 0;
                }
            }
        }
        flush(self, &mut chain);
    }
}

fn is_root(segments: &[String]) -> bool {
    matches!(
        segments.iter().map(String::as_str).collect::<Vec<_>>()[..],
        ["std"] | ["core"] | ["alloc"] | ["crate"] | ["super"] | ["self"]
    )
}

impl<'ast> Visit<'ast> for Checker {
    fn visit_path(&mut self, path: &'ast syn::Path) {
        let segments: Vec<String> = path
            .segments
            .iter()
            .map(|s| plain_ident(&s.ident))
            .collect();
        self.path(&segments);
        syn::visit::visit_path(self, path);
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.use_tree(&mut Vec::new(), &item.tree);
    }

    fn visit_item_extern_crate(&mut self, item: &'ast syn::ItemExternCrate) {
        let name = plain_ident(&item.ident);
        if is_root(std::slice::from_ref(&name)) || FORBIDDEN_CRATES.contains(&name.as_str()) {
            self.violations
                .push(format!("`extern crate {}` is not allowed", item.ident));
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if let Some(last) = mac.path.segments.last() {
            if FORBIDDEN_MACROS.contains(&plain_ident(&last.ident).as_str()) {
                self.violations
                    .push(format!("`{}!` reads the build machine", last.ident));
            }
        }
        self.tokens(mac.tokens.clone());
        syn::visit::visit_macro(self, mac);
    }

    fn visit_attribute(&mut self, attr: &'ast syn::Attribute) {
        if attr.path().is_ident("path") {
            self.violations
                .push("`#[path]` pulls in a file from elsewhere".to_string());
        }
        syn::visit::visit_attribute(self, attr);
    }
}

/// Every violation in one source file.
fn violations(source: &str) -> Vec<String> {
    let file = match syn::parse_file(source) {
        Ok(file) => file,
        Err(e) => return vec![format!("does not parse: {e}")],
    };
    let mut checker = Checker::default();
    checker.visit_file(&file);
    checker.violations
}

/// True when the file opens with `#![forbid(unsafe_code)]`. `forbid`, unlike
/// `deny`, cannot be lifted by an inner `#[allow]`, and in a `mod.rs` it covers
/// every child module.
fn forbids_unsafe_code(source: &str) -> bool {
    let Ok(file) = syn::parse_file(source) else {
        return false;
    };
    file.attrs.iter().any(|attr| {
        matches!(attr.style, syn::AttrStyle::Inner(_))
            && attr.path().is_ident("forbid")
            && attr
                .parse_args_with(
                    syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
                )
                .is_ok_and(|paths| paths.iter().any(|p| p.is_ident("unsafe_code")))
    })
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Violations under `dir`, recursively, as `relative/path: message`.
fn check_tree(dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    rust_files(dir, &mut files);
    files.sort();
    let mut found = Vec::new();
    for file in &files {
        let source = fs::read_to_string(file).unwrap();
        // `/` on every OS, so a message names the same file everywhere.
        let name = file
            .strip_prefix(dir)
            .unwrap()
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        found.extend(
            violations(&source)
                .into_iter()
                .map(|v| format!("{name}: {v}")),
        );
    }
    found
}

#[test]
fn extractor_code_reaches_no_file_system_path_or_engine_internals() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/extractors");
    let mut files = Vec::new();
    rust_files(&dir, &mut files);
    assert!(files.len() >= 2, "expected mod.rs and extractor files");
    let found = check_tree(&dir);
    assert!(
        found.is_empty(),
        "extractor boundary broken:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_extractors_module_forbids_unsafe_code() {
    let mod_rs = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/extractors/mod.rs");
    let source = fs::read_to_string(mod_rs).unwrap();
    assert!(
        forbids_unsafe_code(&source),
        "src/extractors/mod.rs must start with #![forbid(unsafe_code)]"
    );
}

#[test]
fn the_unsafe_check_accepts_only_an_inner_forbid() {
    assert!(forbids_unsafe_code("#![forbid(unsafe_code)]\nfn f() {}"));
    assert!(forbids_unsafe_code(
        "//! docs\n#![forbid(missing_docs, unsafe_code)]"
    ));
    for source in [
        "fn f() {}",
        "#![deny(unsafe_code)]",
        "#![warn(unsafe_code)]",
        "#[forbid(unsafe_code)]\nfn f() {}",
        "#![forbid(missing_docs)]",
        "#![allow(unsafe_code)]",
    ] {
        assert!(!forbids_unsafe_code(source), "{source}");
    }
}

/// Each source is one kind of mutation of an extractor. All must be caught.
const MUTATIONS: &[(&str, &str)] = &[
    ("full path", "fn f() { let _ = std::fs::read(\"x\"); }"),
    (
        "plain import",
        "use std::fs;\nfn f() { let _ = fs::read(\"x\"); }",
    ),
    (
        "aliased import",
        "use std::fs as f;\nfn f2() { let _ = f::read(\"x\"); }",
    ),
    (
        "grouped alias",
        "use std::{fs as f};\nfn g() { let _ = f::read(\"x\"); }",
    ),
    ("nested group", "use std::{io, path::{Path, PathBuf}};"),
    ("std::path type", "fn f(_: &std::path::Path) {}"),
    (
        "std::process",
        "fn f() { let _ = std::process::Command::new(\"ls\"); }",
    ),
    (
        "std::net",
        "fn f() { let _ = std::net::TcpStream::connect(\"x\"); }",
    ),
    ("std::env", "fn f() { let _ = std::env::var(\"HOME\"); }"),
    (
        "core spelling",
        "fn f() { let _ = core::net::Ipv4Addr::LOCALHOST; }",
    ),
    (
        "whole-std alias",
        "use std as s;\nfn f() { let _ = s::fs::read(\"x\"); }",
    ),
    ("std self import", "use std::{self as s};"),
    (
        "glob of std",
        "use std::*;\nfn f() { let _ = fs::read(\"x\"); }",
    ),
    ("glob of crate", "use crate::*;"),
    ("engine import", "use crate::engine::input::FileInput;"),
    ("engine grouped", "use crate::{engine, extract};"),
    (
        "engine via super",
        "use super::super::engine::privacy::Identifiers;",
    ),
    ("engine full path", "fn f() { let _ = crate::engine::run; }"),
    ("Identifiers", "fn f(_: Identifiers) {}"),
    ("Privacy::new", "fn f() { let _ = Privacy::new; }"),
    ("Privacy type", "fn f(_: Privacy) {}"),
    ("Privacy import", "use crate::privacy::Privacy;"),
    (
        "Privacy alias",
        "use crate::privacy::Privacy as P;\nfn f(_: P) {}",
    ),
    (
        "Privacy grouped alias",
        "use crate::privacy::{Privacy as P, PrivacyLevel};",
    ),
    (
        "Privacy via module",
        "use crate::privacy;\nfn f(_: privacy::Privacy) {}",
    ),
    ("Privacy type alias", "type P = crate::privacy::Privacy;"),
    (
        "Privacy in macro",
        "fn f() { let _ = vec![crate::privacy::Privacy::new]; }",
    ),
    ("crate::scan import", "use crate::scan::scan;"),
    ("crate::scan group", "use crate::{extract, scan};"),
    (
        "crate::scan path",
        "fn f() { let _ = crate::scan::ScanOptions::default; }",
    ),
    ("scan via super", "use super::super::scan::scan;"),
    ("scan via self", "use self::scan::scan;"),
    (
        "scan in macro",
        "fn f() { let _ = vec![crate::scan::scan]; }",
    ),
    ("raw std::fs", "fn f() { let _ = std::r#fs::read(\"x\"); }"),
    ("raw import", "use std::r#fs;"),
    ("raw group", "use std::{r#fs as f};"),
    ("raw root", "fn f() { let _ = r#std::fs::read(\"x\"); }"),
    ("raw engine", "use crate::r#engine::run;"),
    ("raw Privacy", "fn f(_: r#Privacy) {}"),
    (
        "raw in macro",
        "fn f() { println!(\"{:?}\", std::r#env::args()); }",
    ),
    ("raw crate scan", "use crate::r#scan::scan;"),
    ("raw macro name", "const S: &str = r#include_str!(\"x\");"),
    ("raw extern crate", "extern crate r#std as s;"),
    (
        "include_str!",
        "const S: &str = include_str!(\"../../Cargo.toml\");",
    ),
    (
        "include_bytes!",
        "const B: &[u8] = include_bytes!(\"../../Cargo.toml\");",
    ),
    ("include!", "include!(\"x.rs\");"),
    ("env!", "const V: &str = env!(\"CARGO_MANIFEST_DIR\");"),
    (
        "option_env!",
        "const V: Option<&str> = option_env!(\"HOME\");",
    ),
    (
        "qualified macro",
        "const S: &str = core::include_str!(\"x\");",
    ),
    (
        "path in macro args",
        "fn f() { println!(\"{:?}\", std::fs::read(\"x\")); }",
    ),
    (
        "path in nested macro",
        "fn f() { vec![[std::env::args()]]; }",
    ),
    (
        "#[path] module",
        "#[path = \"../../engine/walk.rs\"]\nmod walk;",
    ),
    ("walk crate", "use ignore::WalkBuilder;"),
    (
        "tokei::Languages",
        "fn f() { let _ = tokei::Languages::new(); }",
    ),
    ("extern crate std alias", "extern crate std as s;"),
];

/// Sources the checker must accept, so it does not flag everything.
const CLEAN: &[&str] = &[
    "use crate::extract::{Extractor, FileInput};\nuse crate::report::Report;",
    "use std::collections::BTreeMap;\nuse std::borrow::Cow;",
    "use tokei::{Config, LanguageType};",
    "// std::fs::read in a comment\nfn f() { let _ = \"std::fs\"; }",
    "fn f() { let _ = format!(\"{}\", 1); }",
    "use crate::privacy::PrivacyLevel;\nfn f(_: PrivacyLevel) {}",
    "use crate::extract::Scan;\nfn f(scan: &Scan) { let _ = scan.privacy; }",
    "fn f(r#type: u8) -> u8 { r#type }",
];

#[test]
fn every_kind_of_violation_is_caught() {
    for (kind, source) in MUTATIONS {
        assert!(
            !violations(source).is_empty(),
            "the check missed a mutation: {kind}"
        );
    }
}

#[test]
fn ordinary_extractor_code_passes() {
    for source in CLEAN {
        assert_eq!(violations(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn files_in_subdirectories_are_checked() {
    let tmp = tempfile::tempdir().unwrap();
    let nested = tmp.path().join("java/deep");
    fs::create_dir_all(&nested).unwrap();
    fs::write(tmp.path().join("mod.rs"), "pub mod java;\n").unwrap();
    fs::write(tmp.path().join("java/mod.rs"), "pub mod deep;\n").unwrap();
    fs::write(nested.join("mod.rs"), "use std::{fs as f};\n").unwrap();
    let found = check_tree(tmp.path());
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("java/deep/mod.rs"), "{found:?}");
}
