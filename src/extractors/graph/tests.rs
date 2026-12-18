//! Java facts and resolution, on small sources with no identifiers involved.

use tokei::LanguageType;

use super::{java, FileGraph, Index, Language, Resolution, Target};
use crate::extract::PathOrder;
use crate::report::EdgeKind;
use crate::report::EdgeKind::{Extends, Implements, Import, Injects};

/// The edges of a scan of `sources`, as `(file index, kind, resolution)`.
fn resolve_all(sources: &[&str]) -> Vec<(usize, EdgeKind, Resolution)> {
    let files: Vec<FileGraph> = sources
        .iter()
        .map(|source| {
            let facts = java::Java.facts(source).expect("parses");
            FileGraph {
                file: None,
                language: LanguageType::Java,
                root: 0,
                order: PathOrder::for_test(0),
                type_ids: vec![None; facts.types.len()],
                facts,
            }
        })
        .collect();
    let index = Index::new(&files);
    let mut out = Vec::new();
    for (f, file) in files.iter().enumerate() {
        for usage in &file.facts.uses {
            out.push((f, usage.kind, java::Java.resolve(&index, f, usage)));
        }
    }
    out
}

fn external(unit: &str) -> Resolution {
    Resolution::External(unit.to_string())
}

fn ty(file: usize, ty: usize) -> Resolution {
    Resolution::Internal(Target::Type(file, ty))
}

fn unit(name: &str) -> Resolution {
    Resolution::Internal(Target::Unit(name.to_string()))
}

#[test]
fn reads_the_package_types_and_nested_types_of_a_file() {
    let facts = java::Java
        .facts(
            "package a.b;\n\
             public class Outer { class Inner { interface Deep {} } enum Mode { X } }\n\
             record Pair(int x) {}\n\
             @interface Mark {}",
        )
        .unwrap();
    assert_eq!(facts.unit, "a.b");
    assert_eq!(
        facts.types,
        [
            "Outer",
            "Outer.Inner",
            "Outer.Inner.Deep",
            "Outer.Mode",
            "Pair",
            "Mark"
        ]
    );
    assert!(!facts.syntax_errors);
    let default = java::Java.facts("class Loose {}").unwrap();
    assert_eq!(default.unit, "");
}

#[test]
fn imports_resolve_internal_external_and_unresolved() {
    let edges = resolve_all(&[
        "package a;\nimport b.Widget;\nimport b.Missing;\nimport java.util.List;\nimport org.spring.stereotype.*;\nimport b.*;\nimport static b.Widget.make;\nimport static java.lang.Math.abs;\nclass User {}",
        "package b;\npublic class Widget {}",
    ]);
    let imports: Vec<&Resolution> = edges
        .iter()
        .filter(|(f, k, _)| *f == 0 && *k == Import)
        .map(|(_, _, r)| r)
        .collect();
    assert_eq!(
        imports,
        [
            &ty(1, 0),
            &Resolution::Unresolved,
            &external("java.util"),
            &external("org.spring.stereotype"),
            &unit("b"),
            &ty(1, 0),
            &external("java.lang"),
        ]
    );
}

#[test]
fn inheritance_resolves_by_scope() {
    let edges = resolve_all(&[
        // Same package, an explicit import, an on-demand import, java.lang,
        // a qualified name, a nested name and a name nothing explains.
        "package a;\n\
         import c.Imported;\n\
         import d.*;\n\
         class User extends Sibling implements Imported, FromWild, Runnable, e.f.Far, Sibling.Inner, Nowhere {}",
        "package a;\nclass Sibling { interface Inner {} }",
        "package c;\npublic interface Imported {}",
        "package d;\npublic interface FromWild {}",
    ]);
    let user: Vec<(EdgeKind, &Resolution)> = edges
        .iter()
        .filter(|(f, k, _)| *f == 0 && *k != Import)
        .map(|(_, k, r)| (*k, r))
        .collect();
    assert_eq!(
        user,
        [
            (Extends, &ty(1, 0)),
            (Implements, &ty(2, 0)),
            (Implements, &ty(3, 0)),
            (Implements, &external("java.lang")),
            (Implements, &external("e.f")),
            (Implements, &ty(1, 1)),
            (Implements, &Resolution::Unresolved),
        ]
    );
}

#[test]
fn an_explicit_import_beats_the_same_package() {
    let edges = resolve_all(&[
        "package a;\nimport b.Thing;\nclass User extends Thing {}",
        "package a;\nclass Thing {}",
        "package b;\npublic class Thing {}",
    ]);
    assert_eq!(edges[1], (0, Extends, ty(2, 0)));
}

#[test]
fn interfaces_extend_interfaces_and_enums_implement() {
    let edges = resolve_all(&[
        "package a;\ninterface Wide extends Narrow, Other<String> {}\nenum Mode implements Narrow { X }\ninterface Narrow {}",
    ]);
    assert_eq!(
        edges,
        [
            (0, Extends, ty(0, 2)),
            (0, Extends, Resolution::Unresolved),
            (0, Implements, ty(0, 2)),
        ]
    );
}

#[test]
fn injection_is_read_from_annotated_fields_constructors_and_setters() {
    let edges = resolve_all(&["package a;\n\
         import java.util.List;\n\
         class Wired {\n\
           @Autowired private Repo repo;\n\
           @javax.inject.Inject List<Handler> handlers;\n\
           private Plain plain;\n\
           @Autowired Wired(Repo r, int n) {}\n\
           @Resource void setHandler(Handler h) {}\n\
           Wired(Plain p) {}\n\
         }\n\
         class Repo {}\n\
         class Handler {}\n\
         class Plain {}"]);
    let injected: Vec<&Resolution> = edges
        .iter()
        .filter(|(_, k, _)| *k == Injects)
        .map(|(_, _, r)| r)
        .collect();
    assert_eq!(
        injected,
        [
            &ty(0, 1),
            &external("java.util"),
            &ty(0, 2),
            &ty(0, 1),
            &ty(0, 2),
        ]
    );
}

#[test]
fn a_type_nested_in_a_package_name_resolves_through_its_outer_type() {
    let edges = resolve_all(&[
        "package a;\nimport b.Outer.Inner;\nimport b.Outer.*;\nclass User extends Inner {}",
        "package b;\npublic class Outer { public static class Inner {} }",
    ]);
    assert_eq!(edges[0], (0, Import, ty(1, 1)));
    assert_eq!(edges[1], (0, Import, ty(1, 0)));
    assert_eq!(edges[2], (0, Extends, ty(1, 1)));
}
