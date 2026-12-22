//! Facts and resolution, on small sources with no identifiers involved.

use std::collections::HashMap;

use super::{
    csharp, dart, java, js, js_config, kotlin, php, python, rust, swift, FileGraph, Index,
    Language, Resolution, Target,
};
use crate::extract::{FileInput, PathOrder};
use crate::report::EdgeKind;
use crate::report::EdgeKind::{Extends, Implements, Import, Injects};

fn graph_file(
    reader: &dyn Language,
    tree: &[&str],
    path: &str,
    source: &str,
    root: usize,
) -> FileGraph {
    let input = FileInput::for_test_in(tree, path, source);
    let facts = reader.facts(&input, source).expect("parses");
    FileGraph {
        file: None,
        key: input.key(),
        language: super::graph_language(&input).expect("known language"),
        root,
        order: PathOrder::for_test(tree.iter().filter(|t| **t < path).count()),
        type_ids: vec![None; facts.types.len()],
        facts,
    }
}

/// The edges of a scan of `sources` (`(path, text)`, plus any config files),
/// as `(file index, kind, resolution)`, files in the order given.
fn resolve_in(
    reader: &dyn Language,
    sources: &[(&str, &str)],
) -> Vec<(usize, EdgeKind, Resolution)> {
    let tree: Vec<&str> = sources.iter().map(|(path, _)| *path).collect();
    let mut files = Vec::new();
    let mut configs = HashMap::new();
    let mut pubspecs = HashMap::new();
    let mut cargos = HashMap::new();
    for (path, source) in sources {
        let input = FileInput::for_test_in(&tree, path, source);
        if dart::is_pubspec(&input) {
            let pubspec = dart::Pubspec::read(&input, source);
            pubspecs.insert(pubspec.key(), pubspec);
        } else if rust::is_cargo(&input) {
            let cargo = rust::CargoToml::read(&input, source);
            cargos.insert(cargo.key(), cargo);
        } else if js_config::is_config(&input) {
            let config = js_config::PathConfig::read(&input, source);
            configs.insert(config.key(), config);
        } else if super::graph_language(&input).is_some() {
            files.push(graph_file(reader, &tree, path, source, 0));
        }
    }
    let index = Index::new(&files, &configs, &pubspecs, &cargos);
    let mut out = Vec::new();
    for (f, file) in files.iter().enumerate() {
        for usage in &file.facts.uses {
            out.push((f, usage.kind, reader.resolve(&index, f, usage)));
        }
    }
    out
}

fn resolve_all(sources: &[&str]) -> Vec<(usize, EdgeKind, Resolution)> {
    let named: Vec<(String, &str)> = sources
        .iter()
        .enumerate()
        .map(|(i, s)| (format!("f{i}.java"), *s))
        .collect();
    let named: Vec<(&str, &str)> = named.iter().map(|(p, s)| (p.as_str(), *s)).collect();
    resolve_in(&java::Java, &named)
}

fn java_facts(source: &str) -> Option<super::Facts> {
    java::Java.facts(&FileInput::for_test("A.java", source), source)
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
    let facts = java_facts(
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
    let default = java_facts("class Loose {}").unwrap();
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

// ---------------------------------------------------------------- C#

fn cs(sources: &[(&str, &str)]) -> Vec<(usize, EdgeKind, Resolution)> {
    resolve_in(&csharp::CSharp, sources)
}

fn of(edges: &[(usize, EdgeKind, Resolution)], file: usize) -> Vec<(EdgeKind, &Resolution)> {
    edges
        .iter()
        .filter(|(f, _, _)| *f == file)
        .map(|(_, k, r)| (*k, r))
        .collect()
}

fn not_imports(
    edges: &[(usize, EdgeKind, Resolution)],
    file: usize,
) -> Vec<(EdgeKind, &Resolution)> {
    of(edges, file)
        .into_iter()
        .filter(|(k, _)| *k != Import)
        .collect()
}

#[test]
fn csharp_reads_namespaces_types_and_partial_declarations() {
    let facts = |source: &str| {
        csharp::CSharp
            .facts(&FileInput::for_test("A.cs", source), source)
            .unwrap()
    };
    let scoped = facts("namespace A.B;\npublic class C { class In {} }\nenum E {}\ninterface I {}");
    assert_eq!(scoped.unit, "A.B");
    assert_eq!(scoped.types, ["C", "C.In", "E", "I"]);
    assert_eq!(scoped.interfaces, [false, false, false, true]);
    let nested = facts("namespace A { namespace B { class C {} } }");
    assert_eq!(nested.unit, "A.B");
    let global = facts("class C<T> {} class C {}");
    assert_eq!(global.unit, "");
    assert_eq!(global.types, ["C", "C#2"]);
    let empty = facts("namespace Only.Here { }");
    assert_eq!(empty.unit, "Only.Here");
}

#[test]
fn csharp_usings_resolve_namespaces_aliases_statics_and_externals() {
    let edges = cs(&[
        (
            "a.cs",
            "using System;\nusing Lib;\nusing Lib.Nope;\nusing static Lib.Tools;\nusing Short = Lib.Tools;\nusing Gone = Lib.Missing;\nnamespace App;\nclass User {}",
        ),
        ("b.cs", "namespace Lib;\npublic static class Tools {}"),
    ]);
    assert_eq!(
        of(&edges, 0),
        [
            (Import, &external("System")),
            (Import, &unit("Lib")),
            (Import, &Resolution::Unresolved),
            (Import, &ty(1, 0)),
            (Import, &ty(1, 0)),
            (Import, &Resolution::Unresolved),
        ]
    );
}

#[test]
fn csharp_names_resolve_through_enclosing_namespaces_and_usings() {
    let edges = cs(&[
        (
            "a.cs",
            "using Imported;\nnamespace Org.Team.App;\nclass User : Sibling, Outer.Leaf, Wide, Org.Far, Nowhere, Sub.Deep {}",
        ),
        ("b.cs", "namespace Org.Team.App;\npublic class Sibling {}"),
        ("c.cs", "namespace Org;\npublic class Outer { public class Leaf {} }"),
        ("d.cs", "namespace Imported;\npublic class Wide {}"),
        ("e.cs", "namespace Org;\npublic class Far {}"),
        ("f.cs", "namespace Org.Team.App.Sub;\npublic class Deep {}"),
    ]);
    let user: Vec<&Resolution> = not_imports(&edges, 0).into_iter().map(|(_, r)| r).collect();
    assert_eq!(
        user,
        [
            &ty(1, 0),
            &ty(2, 1),
            &ty(3, 0),
            &ty(4, 0),
            &Resolution::Unresolved,
            &ty(5, 0),
        ]
    );
}

#[test]
fn csharp_global_using_applies_to_the_whole_root() {
    let edges = cs(&[
        ("g.cs", "global using Lib;"),
        ("a.cs", "namespace App;\nclass User : Tools {}"),
        ("b.cs", "namespace Lib;\npublic class Tools {}"),
    ]);
    assert_eq!(of(&edges, 0), [(Import, &unit("Lib"))]);
    assert_eq!(of(&edges, 1), [(Extends, &ty(2, 0))]);
}

#[test]
fn csharp_base_lists_split_extends_from_implements_by_syntax() {
    let edges = cs(&[(
        "a.cs",
        "namespace A;\nclass C : Base, IFoo, Other {}\nclass D : IFoo {}\nstruct S : Base {}\ninterface J : IFoo, Base {}\nrecord R(int X) : Base;",
    )]);
    let kinds: Vec<EdgeKind> = edges.iter().map(|(_, k, _)| *k).collect();
    assert_eq!(
        kinds,
        [Extends, Implements, Implements, Implements, Implements, Extends, Extends, Extends]
    );
}

#[test]
fn csharp_injection_needs_an_interface_of_the_scan() {
    let edges = cs(&[(
        "a.cs",
        "namespace A;\nusing Microsoft.Logging;\npublic interface IRepo {}\npublic interface IHandler {}\npublic class Plain {}\n\
         public class Svc {\n  public Svc(IRepo r, ILogger<Svc> l, Plain p, IEnumerable<IHandler> h, int n, string s) {}\n}\n\
         public class Wired(IRepo repo, Plain plain);\n\
         public class Q(System.Collections.Generic.IEnumerable<IRepo> q);",
    )]);
    let injected: Vec<&Resolution> = edges
        .iter()
        .filter(|(_, k, _)| *k == Injects)
        .map(|(_, _, r)| r)
        .collect();
    let skip = Resolution::Skip;
    assert_eq!(
        injected,
        [
            &ty(0, 0),
            &skip,
            &skip,
            &skip,
            &skip,
            &ty(0, 1),
            &ty(0, 0),
            &skip,
            &skip,
            &ty(0, 0)
        ]
    );
}

fn in_roots(
    reader: &dyn Language,
    files: &[(usize, &str, &str)],
) -> Vec<(usize, EdgeKind, Resolution)> {
    let tree: Vec<&str> = files.iter().map(|(_, path, _)| *path).collect();
    let graph: Vec<FileGraph> = files
        .iter()
        .map(|(root, path, source)| graph_file(reader, &tree, path, source, *root))
        .collect();
    let configs = HashMap::new();
    let pubspecs = HashMap::new();
    let cargos = HashMap::new();
    let index = Index::new(&graph, &configs, &pubspecs, &cargos);
    let mut out = Vec::new();
    for (f, file) in graph.iter().enumerate() {
        for usage in &file.facts.uses {
            out.push((f, usage.kind, reader.resolve(&index, f, usage)));
        }
    }
    out
}

#[test]
fn csharp_duplicate_names_resolve_in_the_same_file_then_root_then_path() {
    let base = "namespace p;\npublic interface IBase {}\n";
    let local = "namespace p;\npublic interface IBase {}\nclass Local : IBase {}\n";
    let user = "namespace p;\nclass User : IBase {}\n";
    // Same file wins over another root's declaration.
    let edges = in_roots(
        &csharp::CSharp,
        &[(0, "a/IBase.cs", base), (1, "c/IBase.cs", local)],
    );
    assert_eq!(of(&edges, 1), [(Implements, &ty(1, 0))]);
    // Otherwise the referencing file's own root, whichever root comes first.
    for files in [
        [
            (0, "a/IBase.cs", base),
            (1, "b/IBase.cs", base),
            (1, "b/User.cs", user),
        ],
        [
            (1, "b/IBase.cs", base),
            (0, "a/IBase.cs", base),
            (1, "b/User.cs", user),
        ],
    ] {
        let edges = in_roots(&csharp::CSharp, &files);
        let own = files.iter().position(|f| f.1 == "b/IBase.cs").unwrap();
        assert_eq!(of(&edges, 2), [(Implements, &ty(own, 0))]);
    }
    // With no copy of its own, the smallest path wins in either order.
    let first = in_roots(
        &csharp::CSharp,
        &[
            (0, "z/IBase.cs", base),
            (1, "a/IBase.cs", base),
            (2, "m/User.cs", user),
        ],
    );
    assert_eq!(of(&first, 2), [(Implements, &ty(1, 0))]);
}

// ---------------------------------------------------------------- JS

fn script(sources: &[(&str, &str)]) -> Vec<(usize, EdgeKind, Resolution)> {
    resolve_in(&js::Js, sources)
}

fn file(f: usize) -> Resolution {
    Resolution::Internal(Target::File(f))
}

#[test]
fn js_relative_specifiers_find_extensions_indexes_and_ts_for_js() {
    let edges = script(&[
        (
            "src/a.ts",
            "import './b';\nimport './c.js';\nimport './dir';\nimport './style.css';\nimport './gone';\nimport '../../outside';\nexport * from './b.mjs';",
        ),
        ("src/b.ts", ""),
        ("src/c.ts", ""),
        ("src/dir/index.tsx", ""),
        ("src/style.css", "a {}"),
        ("src/b.mjs", ""),
    ]);
    assert_eq!(
        of(&edges, 0),
        [
            (Import, &file(1)),
            (Import, &file(2)),
            (Import, &file(3)),
            (Import, &Resolution::Skip),
            (Import, &Resolution::Unresolved),
            (Import, &Resolution::Unresolved),
            (Import, &file(4)),
        ]
    );
}

#[test]
fn js_require_and_dynamic_import_read_literals_and_never_evaluate_the_rest() {
    let edges = script(&[
        (
            "a.js",
            "const x = require('./b');\nconst y = import(`./b`);\nconst z = require(name);\nimport(`./${lang}`);\nrequire(\"./b\" + suffix);\nrequire.resolve('./b');\nconst m = obj.require('./b');",
        ),
        ("b.js", ""),
    ]);
    let resolutions: Vec<&Resolution> = edges.iter().map(|(_, _, r)| r).collect();
    assert_eq!(
        resolutions,
        [
            &file(1),
            &file(1),
            &Resolution::Unresolved,
            &Resolution::Unresolved,
            &Resolution::Unresolved,
        ]
    );
}

#[test]
fn js_bare_specifiers_are_external_by_package_name() {
    let edges = script(&[(
        "a.ts",
        "import a from 'react';\nimport b from 'lodash/fp';\nimport c from '@acme/internal-kit/deep/x';\nimport d from 'node:fs';\nimport e from 'https://cdn.example/x.js';\nimport f from '/abs.js';",
    )]);
    let resolutions: Vec<&Resolution> = edges.iter().map(|(_, _, r)| r).collect();
    assert_eq!(
        resolutions,
        [
            &external("react"),
            &external("lodash"),
            &external("@acme/internal-kit"),
            &external("node"),
            &Resolution::Unresolved,
            &Resolution::Unresolved,
        ]
    );
}

#[test]
fn js_paths_aliases_use_the_longest_pattern_base_url_and_extends() {
    let tsconfig = r#"{
        // comment
        "extends": "./tsconfig.base.json",
        "compilerOptions": { "paths": { "@app/*": ["src/app/*"], "@app/special/*": ["src/special/*"], "@one": ["src/one.ts"], "@miss/*": ["src/none/*"], }, /* trailing */ },
    }"#;
    let edges = script(&[
        (
            "src/main.ts",
            "import '@app/x';\nimport '@app/special/y';\nimport '@one';\nimport '@miss/z';\nimport 'src/app/x';\nimport 'react';",
        ),
        ("tsconfig.json", tsconfig),
        (
            "tsconfig.base.json",
            r#"{"compilerOptions":{"baseUrl":"."}}"#,
        ),
        ("src/app/x.ts", ""),
        ("src/special/y.ts", ""),
        ("src/one.ts", ""),
    ]);
    let resolutions: Vec<&Resolution> = edges.iter().map(|(_, _, r)| r).collect();
    assert_eq!(
        resolutions,
        [
            &file(1),
            &file(2),
            &file(3),
            &Resolution::Unresolved,
            &file(1),
            &external("react"),
        ]
    );
}

#[test]
fn js_package_imports_and_workspace_packages_resolve_inside_the_scan() {
    let edges = script(&[
        (
            "app/src/main.ts",
            "import '#util/a';\nimport '#nope';\nimport '@acme/ui';\nimport '@acme/ui/icon';\nimport '@acme/ui/ghost';\nimport '@acme/empty';",
        ),
        (
            "app/package.json",
            r##"{"name":"app","imports":{"#util/*":"./src/util/*.js"}}"##,
        ),
        ("app/src/util/a.js", ""),
        (
            "ui/package.json",
            r#"{"name":"@acme/ui","main":"dist/index.js","source":"src/index.tsx"}"#,
        ),
        ("ui/src/index.tsx", ""),
        ("ui/src/icon.tsx", ""),
        ("empty/package.json", r#"{"name":"@acme/empty"}"#),
    ]);
    let resolutions: Vec<&Resolution> = edges.iter().map(|(_, _, r)| r).collect();
    assert_eq!(
        resolutions,
        [
            &file(1),
            &Resolution::Unresolved,
            &file(2),
            &file(3),
            &Resolution::Unresolved,
            &Resolution::Unresolved,
        ]
    );
}

#[test]
fn js_bases_resolve_through_imports_to_types_or_modules() {
    let edges = script(&[
        (
            "a.ts",
            "import { Base as B, Face } from './b';\nimport * as ns from './b';\nimport Def from './c';\nimport React from 'react';\nconst { Plain } = require('./b');\n\
             class One extends B implements Face, ns.Other {}\nclass Two extends Def {}\nclass Three extends React.Component {}\nclass Four extends Plain {}\nclass Five extends Error {}\nclass Six extends Unknown {}\nclass Seven extends One {}\ninterface Eight extends Face {}",
        ),
        (
            "b.ts",
            "export class Base {}\nexport interface Face {}\nexport class Plain {}",
        ),
        ("c.ts", "export default class Thing {}"),
    ]);
    assert_eq!(
        not_imports(&edges, 0),
        [
            (Extends, &ty(1, 0)),
            (Implements, &ty(1, 1)),
            (Implements, &file(1)),
            (Extends, &file(2)),
            (Extends, &external("react")),
            (Extends, &ty(1, 2)),
            (Extends, &external("global")),
            (Extends, &Resolution::Unresolved),
            (Extends, &ty(0, 0)),
            (Extends, &ty(1, 1)),
        ]
    );
}

// ---------------------------------------------------------------- PHP

fn php_files(sources: &[(&str, &str)]) -> Vec<(usize, EdgeKind, Resolution)> {
    resolve_in(&php::Php, sources)
}

#[test]
fn php_use_statements_cover_classes_functions_constants_and_groups() {
    let edges = php_files(&[
        (
            "a.php",
            "<?php\nnamespace App;\nuse Lib\\Thing;\nuse Lib\\Thing as T;\nuse function Lib\\helper;\nuse const Lib\\K;\nuse Lib\\{Other, Thing as G, function more};\nuse Vendor\\Pkg\\Model;\nuse Lib\\Absent;\nclass User {}",
        ),
        (
            "b.php",
            "<?php\nnamespace Lib;\nclass Thing {}\nclass Other {}",
        ),
    ]);
    assert_eq!(
        of(&edges, 0),
        [
            (Import, &ty(1, 0)),
            (Import, &ty(1, 0)),
            (Import, &unit("Lib")),
            (Import, &unit("Lib")),
            (Import, &ty(1, 1)),
            (Import, &ty(1, 0)),
            (Import, &unit("Lib")),
            (Import, &external("Vendor\\Pkg")),
            (Import, &Resolution::Unresolved),
        ]
    );
}

#[test]
fn php_inheritance_traits_and_names_resolve_by_namespace_and_use() {
    let edges = php_files(&[
        (
            "a.php",
            "<?php\nnamespace App\\Models;\nuse Lib\\Base as Root;\nuse Lib\\Face;\nclass User extends Root implements Face, \\Countable, Sibling, Sub\\Deep, Missing {\n  use Shared, \\Lib\\Mixin;\n}\ninterface I extends Face {}",
        ),
        (
            "b.php",
            "<?php\nnamespace Lib;\nclass Base {}\ninterface Face {}\ntrait Mixin {}",
        ),
        (
            "c.php",
            "<?php\nnamespace App\\Models;\nclass Sibling {}\ntrait Shared {}",
        ),
        ("d.php", "<?php\nnamespace App\\Models\\Sub;\nclass Deep {}"),
        (
            "e.php",
            "<?php\nclass Plain extends Exception implements Countable, Stranger {}",
        ),
    ]);
    assert_eq!(
        not_imports(&edges, 0),
        [
            (Extends, &ty(1, 0)),
            (Implements, &ty(1, 1)),
            (Implements, &external("")),
            (Implements, &ty(2, 0)),
            (Implements, &ty(3, 0)),
            (Implements, &Resolution::Unresolved),
            (Extends, &ty(2, 1)),
            (Extends, &ty(1, 2)),
            (Extends, &ty(1, 1)),
        ]
    );
    assert_eq!(
        of(&edges, 4),
        [
            (Extends, &external("")),
            (Implements, &external("")),
            (Implements, &Resolution::Unresolved),
        ]
    );
}

#[test]
fn php_includes_resolve_literal_paths_and_never_evaluate_the_rest() {
    let edges = php_files(&[
        (
            "web/index.php",
            "<?php\nrequire_once 'lib.php';\ninclude __DIR__ . '/../inc/x.php';\nrequire dirname(__FILE__) . '/lib.php';\ninclude $page;\nrequire \"p/{$a}.php\";\ninclude 'missing.php';\ninclude '/etc/abs.php';\ninclude 'a' . 'b';\nif ($x) { include('lib.php'); }\ninclude \"lib.php\";\ninclude_once(\"lib.php\");\nrequire_once __DIR__ . \"/lib.php\";\ninclude \"a\\\\b.php\";",
        ),
        ("web/lib.php", "<?php"),
        ("inc/x.php", "<?php"),
    ]);
    let resolutions: Vec<&Resolution> = of(&edges, 0).into_iter().map(|(_, r)| r).collect();
    assert_eq!(
        resolutions,
        [
            &file(1),
            &file(2),
            &file(1),
            &Resolution::Unresolved,
            &Resolution::Unresolved,
            &Resolution::Unresolved,
            &Resolution::Unresolved,
            &Resolution::Unresolved,
            &file(1),
            &file(1),
            &file(1),
            &file(1),
            &Resolution::Unresolved,
        ]
    );
}

#[test]
fn php_duplicate_classes_resolve_in_the_same_file_then_root_then_path() {
    let base = "<?php\nnamespace p;\ninterface BI {}\n";
    let local = "<?php\nnamespace p;\ninterface BI {}\nclass Local implements BI {}\n";
    let user = "<?php\nnamespace p;\nclass User implements BI {}\n";
    let edges = in_roots(&php::Php, &[(0, "a/BI.php", base), (1, "c/BI.php", local)]);
    assert_eq!(of(&edges, 1), [(Implements, &ty(1, 0))]);
    for files in [
        [
            (0, "a/BI.php", base),
            (1, "b/BI.php", base),
            (1, "b/User.php", user),
        ],
        [
            (1, "b/BI.php", base),
            (0, "a/BI.php", base),
            (1, "b/User.php", user),
        ],
    ] {
        let edges = in_roots(&php::Php, &files);
        let own = files.iter().position(|f| f.1 == "b/BI.php").unwrap();
        assert_eq!(of(&edges, 2), [(Implements, &ty(own, 0))]);
    }
}

#[test]
fn csharp_deep_nesting_does_not_overflow_the_stack() {
    let depth = 4000;
    let namespaces = format!(
        "{}class C {{}}{}",
        "namespace N {".repeat(depth),
        "}".repeat(depth)
    );
    let generics = format!(
        "class D : {}X{} {{}}",
        "G<".repeat(depth),
        ">".repeat(depth)
    );
    let qualified = format!("class E : {}X {{}}", "a.".repeat(depth));
    for source in [namespaces, generics, qualified] {
        let _ = csharp::CSharp.facts(&FileInput::for_test("A.cs", &source), &source);
    }
}

// ---------------------------------------------------------------- Kotlin

/// The edges of a mixed Java and Kotlin scan, each file read and resolved by
/// its own language against one index.
fn jvm_files(sources: &[(&str, &str)]) -> Vec<(usize, EdgeKind, Resolution)> {
    let tree: Vec<&str> = sources.iter().map(|(path, _)| *path).collect();
    let reader = |path: &str| -> &'static dyn Language {
        if path.ends_with(".kt") {
            &kotlin::Kotlin
        } else {
            &java::Java
        }
    };
    let files: Vec<FileGraph> = sources
        .iter()
        .map(|(path, source)| graph_file(reader(path), &tree, path, source, 0))
        .collect();
    let (configs, pubspecs, cargos) = (HashMap::new(), HashMap::new(), HashMap::new());
    let index = Index::new(&files, &configs, &pubspecs, &cargos);
    let mut out = Vec::new();
    for (f, file) in files.iter().enumerate() {
        for usage in &file.facts.uses {
            out.push((
                f,
                usage.kind,
                reader(sources[f].0).resolve(&index, f, usage),
            ));
        }
    }
    out
}

fn kotlin_facts(source: &str) -> super::Facts {
    kotlin::Kotlin
        .facts(&FileInput::for_test("A.kt", source), source)
        .expect("parses")
}

#[test]
fn kotlin_reads_the_package_and_the_types_as_the_metrics_name_them() {
    let facts = kotlin_facts(
        "package a.b\n\nimport c.D\n\ninterface I\n\nclass Outer {\n    class Inner\n    companion object {\n        fun f() {}\n    }\n    object Single\n}\n\nenum class E {\n    X\n}\n\nobject O\n\nfun top() {\n    class Local\n}\n",
    );
    assert_eq!(facts.unit, "a.b");
    assert_eq!(
        facts.types,
        [
            "I",
            "Outer",
            "Outer.Inner",
            "Outer.Companion",
            "Outer.Single",
            "E",
            "O"
        ]
    );
    assert!(!facts.syntax_errors);
}

#[test]
fn kotlin_imports_supertypes_and_injection_resolve_in_one_jvm_index() {
    let edges = jvm_files(&[
        (
            "src/a/Base.kt",
            "package a\n\nopen class Base\ninterface Port\ninterface Service : Port\nfun helper() {}\nobject Util {\n    const val K = 1\n}\n",
        ),
        (
            "src/b/Use.kt",
            "package b\n\nimport a.Base\nimport a.Util.K\nimport a.helper\nimport a.Gone\nimport a.*\nimport a.Port as P\nimport kotlinx.coroutines.launch\nimport org.springframework.stereotype.Service\n\nclass Child : Base(), P\n\nclass Holder @Inject constructor(private val port: Port, val list: List<Base>) {\n    @Autowired lateinit var base: Base\n}\n",
        ),
        (
            "src/c/Legacy.java",
            "package c;\nimport a.Base;\nimport b.Child;\nclass Legacy extends Base {}\n",
        ),
        (
            "src/a/Mixed.java",
            "package a;\nclass Mixed implements Port {}\n",
        ),
    ]);
    let kt: Vec<_> = edges.iter().filter(|(f, _, _)| *f == 1).collect();
    // Imports: Base, Util.K, helper, Gone, a.*, Port as P, launch, Service.
    assert!(matches!(kt[0].2, Resolution::Internal(Target::Type(0, 0))));
    assert!(matches!(kt[1].2, Resolution::Internal(Target::Type(0, 3))));
    assert!(matches!(&kt[2].2, Resolution::Internal(Target::Unit(u)) if u == "a"));
    assert_eq!(kt[3].2, Resolution::Unresolved);
    assert!(matches!(&kt[4].2, Resolution::Internal(Target::Unit(u)) if u == "a"));
    assert!(matches!(kt[5].2, Resolution::Internal(Target::Type(0, 1))));
    assert_eq!(kt[6].2, Resolution::External("kotlinx.coroutines".into()));
    assert_eq!(
        kt[7].2,
        Resolution::External("org.springframework.stereotype".into())
    );
    // `Child : Base(), P` extends Base and implements the aliased Port.
    assert_eq!((kt[8].1, &kt[8].2), (Extends, &kt[0].2));
    assert_eq!((kt[9].1, &kt[9].2), (Implements, &kt[5].2));
    // The injected constructor parameters, with type arguments, and the
    // injected property.
    let injected: Vec<_> = kt.iter().filter(|(_, k, _)| *k == Injects).collect();
    assert_eq!(injected.len(), 4);
    assert!(injected
        .iter()
        .all(|(_, _, r)| matches!(r, Resolution::Internal(_) | Resolution::External(_))));
    // Java reads Kotlin's types and Kotlin's reads Java's.
    let java: Vec<_> = edges.iter().filter(|(f, _, _)| *f == 2).collect();
    assert!(matches!(
        java[0].2,
        Resolution::Internal(Target::Type(0, 0))
    ));
    assert!(matches!(
        java[1].2,
        Resolution::Internal(Target::Type(1, _))
    ));
    assert!(matches!(
        java[2].2,
        Resolution::Internal(Target::Type(0, 0))
    ));
    let mixed: Vec<_> = edges.iter().filter(|(f, _, _)| *f == 3).collect();
    assert!(matches!(
        mixed[0].2,
        Resolution::Internal(Target::Type(0, 1))
    ));
}

// ---------------------------------------------------------------- Dart

fn dart_files(sources: &[(&str, &str)]) -> Vec<(usize, EdgeKind, Resolution)> {
    resolve_in(&dart::Dart, sources)
}

fn dart_facts(source: &str) -> super::Facts {
    dart::Dart
        .facts(&FileInput::for_test("a.dart", source), source)
        .expect("parses")
}

#[test]
fn dart_reads_the_types_a_file_declares_as_the_metrics_name_them() {
    let facts = dart_facts(
        "class A {}\nmixin M {}\nenum E { x }\nextension X on int {}\nextension on String {}\nextension on num {}\nextension type Id(int v) {}\nclass Alias = A with M;\nclass A {}\n",
    );
    assert_eq!(
        facts.types,
        [
            "A",
            "M",
            "E",
            "X",
            "<extension>",
            "<extension>#2",
            "Id",
            "Alias",
            "A#2"
        ]
    );
    assert!(!facts.syntax_errors);
}

#[test]
fn dart_directives_resolve_relative_package_and_sdk_uris() {
    let edges = dart_files(&[
        ("app/pubspec.yaml", "name: app\n"),
        (
            "app/lib/main.dart",
            "import 'dart:io';\nimport 'dart:async' show Future;\nimport 'package:app/src/a.dart';\nimport 'package:app/src/gone.dart';\nimport 'package:flutter/material.dart';\nimport 'src/a.dart';\nimport 'src/gone.dart';\nimport '../../x/other.dart';\nimport 'file:///abs.dart';\nimport 'package:lib_only';\nexport 'src/a.dart' show A;\npart 'main.part.dart';\n",
        ),
        ("app/lib/src/a.dart", "class A {}"),
        ("app/lib/main.part.dart", "part of '../lib/main.dart';"),
        ("x/pubspec.yaml", "name: other\n"),
        ("x/other.dart", "class O {}"),
    ]);
    let main = of(&edges, 0);
    assert_eq!(
        main,
        [
            (Import, &external("dart:io")),
            (Import, &external("dart:async")),
            (Import, &file(1)),
            (Import, &Resolution::Unresolved),
            (Import, &external("flutter")),
            (Import, &file(1)),
            (Import, &Resolution::Unresolved),
            (Import, &file(3)),
            (Import, &Resolution::Unresolved),
            (Import, &Resolution::Unresolved),
            (Import, &file(1)),
            (Import, &file(2)),
        ]
    );
    // A part file points back at its library.
    assert_eq!(of(&edges, 2), [(Import, &file(0))]);
}

#[test]
fn dart_packages_of_the_scan_resolve_by_pubspec_name_across_roots() {
    let edges = dart_files(&[
        ("pubspec.yaml", "name: app\ndependencies:\n  core:\n    path: packages/core\n"),
        (
            "lib/main.dart",
            "import 'package:core/core.dart';\nimport 'package:core/missing.dart';\nimport 'package:app/main.dart';\n",
        ),
        ("packages/core/pubspec.yaml", "name: core\n"),
        ("packages/core/lib/core.dart", "class Core {}"),
    ]);
    assert_eq!(
        of(&edges, 0),
        [
            (Import, &file(1)),
            (Import, &Resolution::Unresolved),
            (Import, &file(0)),
        ]
    );
}

#[test]
fn dart_conditional_imports_give_one_edge_per_uri() {
    let edges = dart_files(&[
        (
            "a.dart",
            "import 'stub.dart' if (dart.library.io) 'io.dart' if (dart.library.html) 'web.dart';",
        ),
        ("stub.dart", ""),
        ("io.dart", ""),
        ("web.dart", ""),
    ]);
    assert_eq!(
        of(&edges, 0),
        [(Import, &file(1)), (Import, &file(2)), (Import, &file(3))]
    );
}

#[test]
fn dart_heritage_resolves_through_imports_exports_prefixes_and_combinators() {
    let edges = dart_files(&[
        ("pubspec.yaml", "name: app\n"),
        (
            "lib/a.dart",
            "import 'package:flutter/material.dart';\nimport 'package:other/o.dart' show Omit;\nimport 'dart:async';\nimport 'b.dart';\nimport 'hidden.dart' hide Secret;\nimport 'c.dart' as c;\nclass W extends StatelessWidget with Local, Mix implements Face, c.Deep, Secret, Object, Nowhere {}\nclass Local {}\nmixin Mix on Base {}\nmixin Lone on c.Deep {}\nenum E with Mix implements Face { a }\nextension type Id(int v) implements Face {}\nextension X on Base {}",
        ),
        ("lib/b.dart", "export 'barrel.dart' show Face, Base;\nclass Unseen {}"),
        ("lib/barrel.dart", "class Face {}\nclass Base {}\nclass Hidden {}"),
        ("lib/hidden.dart", "class Secret {}"),
        ("lib/c.dart", "class Deep {}"),
    ]);
    let heritage = not_imports(&edges, 0);
    assert_eq!(
        heritage,
        [
            // StatelessWidget: one external package is a candidate.
            (Extends, &external("flutter")),
            (Extends, &ty(0, 1)),
            (Extends, &ty(0, 2)),
            (Implements, &ty(2, 0)),
            (Implements, &ty(4, 0)),
            // Secret is hidden from the import of hidden.dart, so the name
            // has no source in the scan and flutter is the one candidate.
            (Implements, &external("flutter")),
            (Implements, &external("dart:core")),
            // Nowhere: flutter is the one candidate package.
            (Implements, &external("flutter")),
            (Extends, &ty(2, 1)),
            (Extends, &ty(4, 0)),
            (Extends, &ty(0, 2)),
            (Implements, &ty(2, 0)),
            (Implements, &ty(2, 0)),
        ]
    );
}

#[test]
fn dart_a_name_two_packages_could_hold_is_unresolved_and_an_sdk_name_is_attributed() {
    let edges = dart_files(&[
        (
            "a.dart",
            "import 'package:one/one.dart';\nimport 'package:two/two.dart';\nclass A extends Anything {}",
        ),
        ("b.dart", "import 'dart:io';\nclass B extends HttpOverrides {}"),
        ("c.dart", "import 'dart:io';\nimport 'dart:async';\nclass C extends Either {}"),
        ("d.dart", "import 'dart:io';\nimport 'package:flutter/widgets.dart';\nimport 'package:flutter/material.dart';\nclass D extends Widget {}"),
        ("e.dart", "import 'package:flutter/material.dart';\nimport 'package:path/path.dart';\nclass E extends StatefulWidget {}\nclass F extends Anything {}"),
    ]);
    assert_eq!(
        not_imports(&edges, 4),
        [
            (Extends, &external("flutter")),
            (Extends, &Resolution::Unresolved)
        ]
    );
    assert_eq!(not_imports(&edges, 0), [(Extends, &Resolution::Unresolved)]);
    assert_eq!(not_imports(&edges, 1), [(Extends, &external("dart:io"))]);
    assert_eq!(not_imports(&edges, 2), [(Extends, &Resolution::Unresolved)]);
    assert_eq!(not_imports(&edges, 3), [(Extends, &external("flutter"))]);
}

#[test]
fn dart_part_files_share_the_library_scope() {
    let edges = dart_files(&[
        (
            "lib/a.dart",
            "import 'base.dart';\npart 'a.part.dart';\nclass A extends Base {}\nclass Helper {}",
        ),
        (
            "lib/a.part.dart",
            "part of 'a.dart';\nclass P extends Base implements Helper {}",
        ),
        ("lib/base.dart", "class Base {}"),
    ]);
    assert_eq!(
        not_imports(&edges, 1),
        [(Extends, &ty(2, 0)), (Implements, &ty(0, 1))]
    );
    assert_eq!(not_imports(&edges, 0), [(Extends, &ty(2, 0))]);
}

// ---------------------------------------------------------------- Rust

fn rust_files(sources: &[(&str, &str)]) -> Vec<(usize, EdgeKind, Resolution)> {
    resolve_in(&rust::Rust, sources)
}

fn rust_of(edges: &[(usize, EdgeKind, Resolution)], file: usize) -> Vec<Resolution> {
    edges
        .iter()
        .filter(|e| e.0 == file)
        .map(|e| e.2.clone())
        .collect()
}

#[test]
fn rust_mod_declarations_find_their_files_and_the_missing_are_unresolved() {
    let edges = rust_files(&[
        (
            "src/lib.rs",
            "mod a;\nmod gone;\n#[path = \"other/x.rs\"]\nmod b;\nmod inline { mod deep; }\n",
        ),
        ("src/a.rs", "mod child;\n"),
        ("src/a/child.rs", ""),
        ("src/other/x.rs", ""),
        ("src/inline/deep.rs", ""),
    ]);
    assert_eq!(
        rust_of(&edges, 0),
        [file(1), Resolution::Unresolved, file(3), file(4)]
    );
    assert_eq!(rust_of(&edges, 1), [file(2)]);
}

#[test]
fn rust_paths_resolve_through_the_module_tree() {
    let edges = rust_files(&[
        ("src/lib.rs", "mod a;\nmod b;\npub struct Root;\n"),
        (
            "src/a.rs",
            "use crate::b::Thing;\nuse crate::Root;\nuse super::b;\nuse self::inner::X;\nuse crate::b::missing::Y;\nuse crate::nowhere::Z;\nmod inner { pub struct X; }\n",
        ),
        ("src/b.rs", "pub struct Thing;\n"),
    ]);
    assert_eq!(
        rust_of(&edges, 1),
        [
            file(2),
            file(0),
            file(2),
            file(1),
            Resolution::Unresolved,
            Resolution::Unresolved,
        ]
    );
}

#[test]
fn rust_use_trees_give_one_edge_per_name_and_globs_name_the_module() {
    let edges = rust_files(&[
        ("src/lib.rs", "mod a;\nmod b;\n"),
        (
            "src/a.rs",
            "use crate::b::{self, B, c::D as E};\nuse std::{fmt, io::Read};\nuse crate::b::*;\n",
        ),
        ("src/b.rs", "pub struct B;\nmod c;\n"),
        ("src/b/c.rs", "pub struct D;\n"),
    ]);
    assert_eq!(
        rust_of(&edges, 1),
        [
            file(2),
            file(2),
            file(3),
            external("std"),
            external("std"),
            file(2)
        ]
    );
}

#[test]
fn rust_super_and_self_work_in_inline_modules_and_nested_files() {
    let edges = rust_files(&[
        (
            "src/main.rs",
            "mod util;\nfn run() {}\n#[cfg(test)]\nmod tests { use super::*; use super::util::helper; }\n",
        ),
        ("src/util.rs", "mod deep;\npub fn helper() {}\n"),
        (
            "src/util/deep.rs",
            "use super::helper;\nuse super::super::run;\nuse super::super::super::nope;\n",
        ),
    ]);
    assert_eq!(rust_of(&edges, 0), [file(1), file(0), file(1)]);
    assert_eq!(
        rust_of(&edges, 2),
        [file(1), file(0), Resolution::Unresolved]
    );
}

#[test]
fn rust_crates_are_internal_in_a_workspace_and_external_otherwise() {
    let edges = rust_files(&[
        ("Cargo.toml", "[workspace]\nmembers = [\"core\", \"app\"]\n"),
        ("core/Cargo.toml", "[package]\nname = \"my-core\"\n"),
        ("core/src/lib.rs", "pub mod net;\n"),
        ("core/src/net.rs", "pub struct Client;\n"),
        ("app/Cargo.toml", "[package]\nname = \"app\"\n"),
        (
            "app/src/main.rs",
            "use my_core::net::Client;\nuse my_core::Top;\nuse serde::Serialize;\nuse ::tokio::spawn;\nuse app::thing;\nextern crate rand;\nuse std::fmt;\nuse core::mem;\n",
        ),
    ]);
    assert_eq!(
        rust_of(&edges, 2),
        [
            file(1),
            Resolution::Unresolved,
            external("serde"),
            external("tokio"),
            external("app"),
            external("rand"),
            external("std"),
            external("core"),
        ]
    );
}

#[test]
fn rust_names_bound_in_the_module_shadow_crates_and_follow_their_use() {
    let edges = rust_files(&[
        ("src/lib.rs", "mod shapes;\nmod prelude;\n"),
        ("src/shapes.rs", "pub enum Kind { A }\n"),
        (
            "src/prelude.rs",
            "pub use crate::shapes::*;\nuse crate::shapes::Kind;\nuse Kind::A;\nuse crate::prelude::Anything;\n",
        ),
    ]);
    assert_eq!(
        rust_of(&edges, 2),
        [file(1), file(1), file(1), file(2)],
        "a glob re-export holds the names it cannot list"
    );
}

#[test]
fn rust_files_no_root_reaches_have_no_crate_paths_but_still_name_crates() {
    let edges = rust_files(&[
        ("loose.rs", "use crate::a::B;\nuse serde::X;\n"),
        ("src/lib.rs", ""),
    ]);
    assert_eq!(
        rust_of(&edges, 0),
        [Resolution::Unresolved, external("serde")]
    );
}

#[test]
fn rust_deep_nesting_does_not_overflow_the_stack() {
    let depth = 4000;
    let modules = format!("{}use a::b;{}", "mod m {".repeat(depth), "}".repeat(depth));
    let lists = format!("use {}a{};", "a::{".repeat(depth), "}".repeat(depth));
    let paths = format!("use {}x;", "a::".repeat(depth));
    for source in [modules, lists, paths] {
        let _ = rust::Rust.facts(&FileInput::for_test("a.rs", &source), &source);
    }
}
fn python_files(sources: &[(&str, &str)]) -> Vec<(usize, EdgeKind, Resolution)> {
    resolve_in(&python::Python, sources)
}

#[test]
fn python_reads_the_package_and_the_classes_a_file_declares() {
    let source = "class A(Base, metaclass=M):\n    class Inner:\n        pass\n\ndef f():\n    class Local:\n        pass\n\nif True:\n    class A:\n        pass\nclass B(Generic[T], mod.Base):\n    pass\n";
    let input = FileInput::for_test_in(
        &[
            "src/app/__init__.py",
            "src/app/db/__init__.py",
            "src/app/db/models.py",
        ],
        "src/app/db/models.py",
        source,
    );
    let facts = python::Python.facts(&input, source).unwrap();
    assert_eq!(facts.unit, "app.db");
    assert_eq!(facts.types, ["A", "A.Inner", "A#2", "B"]);
    assert!(!facts.syntax_errors);
    let outside = FileInput::for_test_in(&["scripts/run.py"], "scripts/run.py", "x = 1\n");
    assert_eq!(
        python::Python.facts(&outside, "x = 1\n").unwrap().unit,
        "scripts"
    );
}

#[test]
fn python_imports_resolve_absolute_relative_and_src_layout() {
    let edges = python_files(&[
        (
            "src/app/main.py",
            "import os\nimport requests.auth\nimport app.util\nimport app.gone\nfrom app import util, other\nfrom . import util as u\nfrom .util import helper\nfrom ..outside import x\nfrom __future__ import annotations\nfrom app.util import *\nimport app.sub.deep as d\n",
        ),
        ("src/app/__init__.py", ""),
        ("src/app/util.py", "def helper(): pass\n"),
        ("src/app/sub/__init__.py", ""),
        ("src/app/sub/deep.py", ""),
        ("tests/test_main.py", "import app.util\nfrom app.sub import deep\nimport util\n"),
    ]);
    let of = |f: usize| -> Vec<Resolution> {
        edges
            .iter()
            .filter(|(file, ..)| *file == f)
            .map(|(.., r)| r.clone())
            .collect()
    };
    assert_eq!(
        of(0),
        [
            external("os"),
            external("requests"),
            file(2),
            Resolution::Unresolved,
            file(2),
            file(1),
            file(2),
            file(1),
            file(2),
            Resolution::Unresolved,
            file(2),
            file(4),
        ]
    );
    assert_eq!(of(5), [file(2), file(4), file(3), external("util")]);
}

#[test]
fn python_bases_resolve_through_the_names_imports_bind() {
    let edges = python_files(&[
        (
            "app/__init__.py",
            "",
        ),
        (
            "app/base.py",
            "class Base: pass\nclass Mixin: pass\n",
        ),
        (
            "app/models.py",
            "import app.base as b\nfrom app.base import Base, Mixin as M\nfrom django.db import models\nfrom app import base\n\nclass A(Base, M): pass\nclass B(b.Base, base.Mixin): pass\nclass C(models.Model, A, object): pass\nclass D(Missing): pass\n",
        ),
    ]);
    let extends: Vec<Resolution> = edges
        .iter()
        .filter(|(_, kind, _)| *kind == Extends)
        .map(|(.., r)| r.clone())
        .collect();
    assert_eq!(
        extends,
        [
            ty(1, 0),
            ty(1, 1),
            ty(1, 0),
            ty(1, 1),
            external("django"),
            ty(2, 0),
            external("builtins"),
            Resolution::Unresolved,
        ]
    );
}

#[test]
fn swift_reads_the_module_the_types_and_the_heritage_of_a_file() {
    let source = "import Foundation\n@testable import struct App.Model\n\nclass A: Base, Codable, P<Int> {\n    class Inner {}\n    func f() { class Local {} }\n}\nstruct S: P {}\nprotocol P: Q {}\nextension A: Equatable { struct Nested {} }\nextension Unknown: P {}\nclass A {}\n";
    let input = FileInput::for_test_in(&["Sources/App/A.swift"], "Sources/App/A.swift", source);
    let facts = swift::Swift.facts(&input, source).unwrap();
    assert_eq!(facts.unit, "App");
    assert_eq!(facts.types, ["A", "A.Inner", "S", "P", "A#2.Nested", "A#3"]);
    assert!(!facts.syntax_errors);
    let kinds: Vec<(Option<usize>, EdgeKind)> =
        facts.uses.iter().map(|u| (u.from, u.kind)).collect();
    assert_eq!(
        kinds,
        [
            (None, Import),
            (None, Import),
            (Some(0), Extends),
            (Some(0), Implements),
            (Some(0), Implements),
            (Some(2), Implements),
            (Some(3), Extends),
            (Some(0), Implements),
            (None, Implements),
        ]
    );
    let xcode = FileInput::for_test_in(&["MyApp/Views/V.swift"], "MyApp/Views/V.swift", "");
    assert_eq!(swift::Swift.facts(&xcode, "").unwrap().unit, "MyApp");
    let tests = FileInput::for_test_in(&["Tests/AppTests/T.swift"], "Tests/AppTests/T.swift", "");
    assert_eq!(swift::Swift.facts(&tests, "").unwrap().unit, "AppTests");
}

#[test]
fn swift_imports_and_names_resolve_by_module() {
    let edges = resolve_in(
        &swift::Swift,
        &[
            (
                "Sources/App/Main.swift",
                "import Foundation\nimport Core\nimport Alamofire\nclass Main: Base, Codable, Session, Missing {}\n",
            ),
            ("Sources/Core/Base.swift", "open class Base {}\n"),
            (
                "Sources/Other/Hidden.swift",
                "class Missing {}\n",
            ),
            (
                "Tests/AppTests/MainTests.swift",
                "import XCTest\n@testable import App\nclass MainTests: XCTestCase {}\n",
            ),
        ],
    );
    let of = |f: usize| -> Vec<Resolution> {
        edges
            .iter()
            .filter(|(file, ..)| *file == f)
            .map(|(.., r)| r.clone())
            .collect()
    };
    assert_eq!(
        of(0),
        [
            external("Foundation"),
            unit("Core"),
            external("Alamofire"),
            ty(1, 0),
            external("Swift"),
            external("Alamofire"),
            external("Alamofire"),
        ]
    );
    assert_eq!(of(3), [external("XCTest"), unit("App"), external("XCTest")]);
}

#[test]
fn a_component_is_a_module_of_the_javascript_graph() {
    let edges = resolve_in(
        &js::Js,
        &[
            ("main.ts", "import App from './App.vue';\n"),
            (
                "App.vue",
                "<script lang=\"ts\">import './a'</script>\n<script setup lang=\"ts\">\nimport Bare from './Bare.vue'\n</script>\n",
            ),
            ("a.ts", "export {};\n"),
            ("Bare.vue", "<template><p>a</p></template>\n"),
        ],
    );
    let targets: Vec<_> = edges.iter().map(|(from, _, to)| (*from, to)).collect();
    assert_eq!(targets.len(), 3);
    assert!(matches!(targets[0], (0, Resolution::Internal(_))));
    assert!(matches!(targets[1], (1, Resolution::Internal(_))));
    // A component with no script is not a module of the graph.
    assert!(!matches!(targets[2], (1, Resolution::Internal(_))));
}
