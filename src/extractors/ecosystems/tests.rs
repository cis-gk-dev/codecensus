use super::{csharp, java};
use crate::report::{
    CsharpAttribute as CA, CsharpCount as CC, CsharpIndicator as CI, CsharpNamespace as CN,
    JavaAnnotation as JA, JavaCount as JC, JavaIndicator as JI, JavaNamespace as JN,
};

#[test]
fn java_imports_pick_frameworks_and_count_namespaces() {
    let f = java::read_for_test(
        "A.java",
        "package x;\nimport org.springframework.boot.SpringApplication;\n\
         import org.springframework.stereotype.Service;\nimport static org.apache.struts.action.Action.*;\n\
         import javax.servlet.http.HttpServlet;\nimport javax.swing.JFrame;\n\
         import jakarta.persistence.Entity;\nimport lombok.Data;\nimport com.client.Thing;\n\
         class A {}\n",
    );
    assert!(f.source);
    assert_eq!(f.indicators[&JI::SpringBoot], 1);
    assert_eq!(f.indicators[&JI::SpringFramework], 1);
    assert_eq!(f.indicators[&JI::Struts1], 1);
    assert_eq!(f.indicators[&JI::Servlet], 1);
    assert_eq!(f.indicators[&JI::Jpa], 1);
    assert_eq!(f.indicators[&JI::Lombok], 1);
    assert_eq!(f.namespaces[&JN::Javax], 2);
    assert_eq!(f.namespaces[&JN::JavaxEe], 1);
    assert_eq!(f.namespaces[&JN::Jakarta], 1);
    assert!(!f.indicators.contains_key(&JI::Struts2));
}

#[test]
fn java_annotations_use_a_fixed_vocabulary_and_unknown_ones_are_other() {
    let f = java::read_for_test(
        "A.java",
        "@Service @AcmeSecretMarker(value = \"hidden\")\nclass A {\n  @org.foo.Autowired B b;\n  \
         @Override @com.acme.PayrollRule void m() {}\n  // @Entity in a comment\n  \
         String s = \"@Controller\";\n}\n",
    );
    assert_eq!(f.annotations[&JA::Service], 1);
    assert_eq!(f.annotations[&JA::Autowired], 1);
    assert_eq!(f.annotations[&JA::Override], 1);
    assert_eq!(f.annotations[&JA::Other], 2);
    assert!(!f.annotations.contains_key(&JA::Entity));
    assert!(!f.annotations.contains_key(&JA::Controller));
}

#[test]
fn java_descriptors_are_read_by_name_and_by_root_element() {
    let cases: &[(&str, &str, JI)] = &[
        ("WEB-INF/web.xml", "<web-app/>", JI::WebXml),
        ("WEB-INF/weblogic.xml", "<weblogic-web-app/>", JI::Weblogic),
        ("WEB-INF/jboss-web.xml", "<jboss-web/>", JI::Jboss),
        (
            "META-INF/application.xml",
            "<application/>",
            JI::ApplicationXml,
        ),
        ("src/struts-config.xml", "<struts-config/>", JI::Struts1),
        ("src/struts.xml", "<struts/>", JI::Struts2),
        ("src/Order.hbm.xml", "<hibernate-mapping/>", JI::Hibernate),
        ("src/odd-name.xml", "<hibernate-mapping/>", JI::Hibernate),
        ("src/dao.xml", "<mapper namespace='x'/>", JI::MyBatis),
        (
            "src/ctx.xml",
            "<beans xmlns='http://www.springframework.org/schema/beans'/>",
            JI::SpringXml,
        ),
        ("src/beans.xml", "<beans xmlns='urn:cdi'/>", JI::Cdi),
        ("META-INF/persistence.xml", "<persistence/>", JI::Jpa),
        ("WEB-INF/faces-config.xml", "<faces-config/>", JI::Jsf),
        ("META-INF/ejb-jar.xml", "<ejb-jar/>", JI::Ejb),
        ("META-INF/context.xml", "<Context/>", JI::TomcatContext),
    ];
    for (path, text, expected) in cases {
        let f = java::read_for_test(path, text);
        assert_eq!(f.indicators.get(expected), Some(&1), "{path}");
        assert!(!f.source);
    }
    let elsewhere = java::read_for_test("docs/application.xml", "<application/>");
    assert!(elsewhere.is_empty());
    let unrelated = java::read_for_test("src/data.xml", "<root/>");
    assert!(unrelated.is_empty());
}

#[test]
fn jsp_scriptlets_and_facelets_are_counted_not_read() {
    let f = java::read_for_test(
        "web/Index.jsp",
        "<%@ page %><% a(); %><% b(); %><%= x %><%! int y; %><%-- <% c(); %> --%>",
    );
    assert_eq!(f.counts[&JC::JspFiles], 1);
    assert_eq!(f.counts[&JC::JspScriptlets], 2);
    assert_eq!(f.counts[&JC::JspExpressions], 1);
    assert_eq!(f.counts[&JC::JspDeclarations], 1);
    assert_eq!(f.counts[&JC::JspDirectives], 1);
    let x = java::read_for_test(
        "web/page.xhtml",
        "<html xmlns:h=\"http://xmlns.jcp.org/jsf/html\"/>",
    );
    assert_eq!(x.counts[&JC::XhtmlFiles], 1);
    assert_eq!(x.indicators[&JI::Jsf], 1);
    let plain = java::read_for_test("web/page.xhtml", "<html/>");
    assert!(!plain.indicators.contains_key(&JI::Jsf));
}

#[test]
fn csharp_usings_attributes_and_async_are_counted() {
    let f = csharp::read_for_test(
        "A.cs",
        "using System.Web.Mvc;\nusing System.Web.UI;\nusing System.Web.Http;\n\
         using System.Windows.Forms;\nusing System.Data.Entity;\nusing Interop.Excel;\n\
         using static Microsoft.AspNetCore.Http.Results;\nusing Alias = System.ServiceModel.Channels;\n\
         using Acme.Billing;\n\
         [ServiceContract]\npublic class A {\n  [DllImport(\"user32.dll\")] static extern int M();\n  \
         [AcmeSecret] [ComImport] void N() {}\n  async Task P() { await Q(); await R(); \
         Func<Task> f = async () => { }; }\n}\n\
         var b = WebApplication.CreateBuilder(args);\n",
    );
    for (indicator, n) in [
        (CI::AspNetMvc, 1),
        (CI::WebForms, 1),
        (CI::AspNetWebApi, 1),
        (CI::WinForms, 1),
        (CI::EntityFramework6, 1),
        (CI::ComInterop, 2),
        (CI::AspNetCore, 1),
        (CI::Wcf, 2),
        (CI::PInvoke, 1),
        (CI::AspNetCoreStartup, 1),
    ] {
        assert_eq!(f.indicators.get(&indicator), Some(&n), "{indicator:?}");
    }
    assert_eq!(f.annotations[&CA::DllImport], 1);
    assert_eq!(f.annotations[&CA::Other], 1);
    assert_eq!(f.namespaces[&CN::Interop], 1);
    assert_eq!(f.counts[&CC::AwaitExpressions], 2);
    assert_eq!(f.counts[&CC::AsyncFunctions], 2);
}

#[test]
fn csharp_markup_and_config_files() {
    let aspx = csharp::read_for_test("Default.aspx", "<%@ Page %><% a(); %><%= b %><%# c %>");
    assert_eq!(aspx.counts[&CC::AspxFiles], 1);
    assert_eq!(aspx.counts[&CC::InlineCodeBlocks], 1);
    assert_eq!(aspx.counts[&CC::InlineExpressions], 1);
    assert_eq!(aspx.counts[&CC::DataBindings], 1);
    assert_eq!(aspx.counts[&CC::Directives], 1);
    assert_eq!(aspx.indicators[&CI::WebForms], 1);
    assert_eq!(
        csharp::read_for_test("S.svc", "<%@ ServiceHost %>").indicators[&CI::Wcf],
        1
    );
    let behind = csharp::read_for_test("Default.aspx.designer.cs", "class A {}");
    assert_eq!(behind.counts[&CC::CodeBehindFiles], 1);
    let plain = csharp::read_for_test("Default.cs", "class A {}");
    assert!(!plain.counts.contains_key(&CC::CodeBehindFiles));
    let config = csharp::read_for_test(
        "Web.config",
        "<configuration><system.serviceModel/><entityFramework/></configuration>",
    );
    assert_eq!(config.indicators[&CI::IisConfig], 1);
    assert_eq!(config.indicators[&CI::Wcf], 1);
    assert_eq!(config.indicators[&CI::EntityFramework6], 1);
    assert_eq!(
        csharp::read_for_test("Global.asax", "<%@ Application %>").indicators[&CI::GlobalAsax],
        1
    );
}

#[test]
fn namespace_less_beans_is_spring_not_cdi() {
    let dtd = "<?xml version=\"1.0\"?>\n<!DOCTYPE beans PUBLIC \"-//SPRING//DTD BEAN//EN\" \
               \"http://www.springframework.org/dtd/spring-beans.dtd\">\n<beans></beans>";
    for path in [
        "WEB-INF/applicationContext.xml",
        "WEB-INF/dispatcher-servlet.xml",
        "WEB-INF/action-servlet.xml",
    ] {
        let f = java::read_for_test(path, dtd);
        assert_eq!(f.indicators.get(&JI::SpringXml), Some(&1), "{path}");
        assert!(!f.indicators.contains_key(&JI::Cdi), "{path}");
    }
}

#[test]
fn beans_decision_covers_name_and_content() {
    let spring_ns = "<beans xmlns='http://www.springframework.org/schema/beans'/>";
    let spring_prefixed = "<b:beans xmlns:b='http://www.springframework.org/schema/beans'/>";
    let dtd = "<!DOCTYPE beans PUBLIC \"-//SPRING//DTD BEAN 2.0//EN\" \
               \"http://www.springframework.org/dtd/spring-beans-2.0.dtd\"><beans/>";
    let javaee = "<beans xmlns='http://xmlns.jcp.org/xml/ns/javaee'/>";
    let jakarta = "<beans xmlns='https://jakarta.ee/xml/ns/jakartaee'/>";
    let none = "<beans/>";
    let cases = [
        (spring_ns, JI::SpringXml, JI::SpringXml),
        (spring_prefixed, JI::SpringXml, JI::SpringXml),
        (dtd, JI::SpringXml, JI::SpringXml),
        (javaee, JI::Cdi, JI::Cdi),
        (jakarta, JI::Cdi, JI::Cdi),
        (none, JI::Cdi, JI::SpringXml),
    ];
    for (text, named, other) in cases {
        for path in ["WEB-INF/beans.xml", "src/Beans.xml", "META-INF/BEANS.XML"] {
            let f = java::read_for_test(path, text);
            assert_eq!(f.indicators.len(), 1, "{path} {text}");
            assert_eq!(f.indicators.get(&named), Some(&1), "{path} {text}");
        }
        for path in ["WEB-INF/dispatcher-servlet.xml", "conf/ctx.xml"] {
            let f = java::read_for_test(path, text);
            assert_eq!(f.indicators.len(), 1, "{path} {text}");
            assert_eq!(f.indicators.get(&other), Some(&1), "{path} {text}");
        }
        let f = java::read_for_test("WEB-INF/applicationContext.xml", text);
        assert_eq!(f.indicators.len(), 1, "applicationContext {text}");
    }
    let f = java::read_for_test("WEB-INF/beans.xml", "");
    assert_eq!(f.indicators.get(&JI::Cdi), Some(&1));
    assert_eq!(f.indicators.len(), 1);
}

#[test]
fn javax_inject_is_javax_ee_but_not_cdi() {
    let f = java::read_for_test(
        "A.java",
        "import javax.inject.Inject;\nimport javax.mvc.Controller;\nclass A {}\n",
    );
    assert_eq!(f.namespaces[&JN::JavaxEe], 2);
    assert!(!f.indicators.contains_key(&JI::Cdi));
    let f = java::read_for_test(
        "B.java",
        "import javax.enterprise.context.RequestScoped;\nclass B {}\n",
    );
    assert_eq!(f.indicators.get(&JI::Cdi), Some(&1));
}

#[test]
fn annotation_wildcard_counts_as_javax_only() {
    let f = java::read_for_test("A.java", "import javax.annotation.*;\nclass A {}\n");
    assert_eq!(f.namespaces[&JN::Javax], 1);
    assert!(!f.namespaces.contains_key(&JN::JavaxEe));
    let f = java::read_for_test(
        "B.java",
        "import javax.annotation.security.*;\nclass B {}\n",
    );
    assert_eq!(f.namespaces[&JN::JavaxEe], 1);
}

#[test]
fn javax_ee_counts_only_packages_that_moved() {
    let moved = "import javax.servlet.http.HttpServlet;\nimport javax.annotation.PostConstruct;\n\
                 import javax.annotation.security.RolesAllowed;\nimport javax.transaction.Transactional;\n\
                 import javax.xml.bind.JAXBContext;\nimport javax.ws.rs.GET;\nclass A {}\n";
    assert_eq!(
        java::read_for_test("A.java", moved).namespaces[&JN::JavaxEe],
        6
    );
    let stayed = "import javax.annotation.Nullable;\nimport javax.annotation.meta.When;\n\
                  import javax.annotation.concurrent.GuardedBy;\nimport javax.annotation.Nonnull;\n\
                  import javax.annotation.processing.Processor;\nimport javax.transaction.xa.XAResource;\n\
                  import javax.swing.JFrame;\nimport javax.net.ssl.SSLContext;\nclass A {}\n";
    let f = java::read_for_test("A.java", stayed);
    assert_eq!(f.namespaces[&JN::Javax], 8);
    assert!(!f.namespaces.contains_key(&JN::JavaxEe));
}

#[test]
fn csharp_counts_await_foreach_and_using_and_web_hosting_only() {
    let f = csharp::read_for_test(
        "A.cs",
        "class A { async Task M() { await foreach (var x in s) { } await using (var d = o) { } \
         await using var e = o; await Q(); } }\n",
    );
    assert_eq!(f.counts[&CC::AwaitExpressions], 4);
    let worker =
        csharp::read_for_test("P.cs", "var h = Host.CreateDefaultBuilder(args).Build();\n");
    assert!(!worker.indicators.contains_key(&CI::AspNetCoreStartup));
    let web = csharp::read_for_test(
        "P.cs",
        "Host.CreateDefaultBuilder(args).ConfigureWebHostDefaults(w => w.UseStartup<S>());\n",
    );
    assert_eq!(web.indicators[&CI::AspNetCoreStartup], 2);
    let page = csharp::read_for_test("D.aspx", "<%: a %><%$ b %>");
    assert_eq!(page.counts[&CC::InlineExpressions], 1);
    assert_eq!(page.counts[&CC::DataBindings], 1);
}

#[test]
fn dart_flutter_imports_widgets_and_constructs() {
    use super::dart;
    use crate::report::{DartCount as DC, DartIndicator as DI};
    let f = dart::read_for_test(
        "lib/main.dart",
        "// @dart=2.9\nimport 'package:flutter/material.dart';\nimport 'package:flutter/cupertino.dart';\n\
         import 'package:flutter_riverpod/flutter_riverpod.dart';\nimport 'package:firebase_auth/firebase_auth.dart';\n\
         import 'package:acme_internal/secret.dart';\nimport 'dart:ffi';\nimport 'dart:html';\n\
         part 'main.g.dart';\n// ignore: unused_import\nclass A extends StatelessWidget { Widget build(c) { dynamic x = 1; return Text('a'); } }\n\
         class B extends StatefulWidget {}\nclass _S extends State<B> { Future<void> f() async { await g(); } }\n\
         mixin M {}\nenum E { a }\n// import 'package:redux/redux.dart';\n",
    );
    assert!(f.source);
    assert_eq!(f.indicators[&DI::Flutter], 2);
    assert_eq!(f.indicators[&DI::FlutterMaterial], 1);
    assert_eq!(f.indicators[&DI::FlutterCupertino], 1);
    assert_eq!(f.indicators[&DI::Riverpod], 1);
    assert_eq!(f.indicators[&DI::Firebase], 1);
    assert_eq!(f.indicators[&DI::Ffi], 1);
    assert_eq!(f.indicators[&DI::LegacyWeb], 1);
    assert_eq!(
        f.indicators.len(),
        7,
        "an unlisted package and a comment name nothing"
    );
    assert_eq!(f.counts[&DC::StatelessWidgets], 1);
    assert_eq!(f.counts[&DC::StatefulWidgets], 1);
    assert_eq!(f.counts[&DC::States], 1);
    assert_eq!(f.counts[&DC::Types], 5);
    assert_eq!(f.counts[&DC::Awaits], 1);
    assert_eq!(f.counts[&DC::DynamicTypes], 1);
    assert_eq!(f.counts[&DC::Parts], 1);
    assert_eq!(f.counts[&DC::IgnoreComments], 1);
    assert_eq!(f.counts[&DC::NullSafetyOptOuts], 1);
}

#[test]
fn dart_pubspec_and_platform_files() {
    use super::dart;
    use crate::report::DartIndicator as DI;
    let f = dart::read_for_test(
        "pubspec.yaml",
        "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n  bloc: ^8.0.0\n  acme_private: ^1.0.0\ndev_dependencies:\n  build_runner: ^2.0.0\nflutter:\n  uses-material-design: true\n",
    );
    assert!(!f.source);
    assert_eq!(f.indicators[&DI::Flutter], 1);
    assert!(f.indicators.contains_key(&DI::Bloc));
    assert!(f.indicators.contains_key(&DI::BuildRunner));
    assert_eq!(f.indicators.len(), 3);
    for (path, text, expected) in [
        (
            "android/app/src/main/AndroidManifest.xml",
            "<manifest/>",
            DI::PlatformAndroid,
        ),
        ("ios/Runner/Info.plist", "<plist/>", DI::PlatformIos),
        ("macos/Runner/Info.plist", "<plist/>", DI::PlatformMacos),
        ("linux/CMakeLists.txt", "project(x)", DI::PlatformLinux),
        ("windows/CMakeLists.txt", "project(x)", DI::PlatformWindows),
        (
            "web/index.html",
            "<script src=\"flutter_bootstrap.js\" async></script>",
            DI::PlatformWeb,
        ),
    ] {
        let f = dart::read_for_test(path, text);
        assert!(f.indicators.contains_key(&expected), "{path}");
    }
    assert!(dart::read_for_test("web/index.html", "<html/>")
        .indicators
        .is_empty());
}

#[test]
fn kotlin_imports_modifiers_and_constructs() {
    use super::kotlin;
    use crate::report::{KotlinCount as KC, KotlinIndicator as KI};

    let f = kotlin::read_for_test(
        "app/src/main/kotlin/A.kt",
        "package a\nimport android.os.Bundle\nimport androidx.compose.runtime.Composable\n\
         import androidx.room.Dao\nimport io.ktor.server.application.*\nimport kotlinx.coroutines.launch\n\
         import org.springframework.stereotype.Service\nimport com.acme.secret.Thing\n\
         import androidx_fake.X\n// import dagger.hilt.Foo\n\
         data class D(val a: Int)\nsealed interface S\n\
         @Composable\nfun Screen() {}\n\
         suspend fun load() {}\nfun String.shout() = this\n\
         object O\nclass C {\n    lateinit var x: String\n    fun f(s: String?) = s!!\n}\n\
         expect fun p()\nactual fun q() {}\n",
    );
    assert!(f.source);
    for indicator in [
        KI::Android,
        KI::JetpackCompose,
        KI::Room,
        KI::Ktor,
        KI::Coroutines,
        KI::SpringBoot,
    ] {
        assert!(f.indicators.contains_key(&indicator), "{indicator:?}");
    }
    assert!(!f.indicators.contains_key(&KI::Hilt));
    assert_eq!(f.counts[&KC::DataClasses], 1);
    assert_eq!(f.counts[&KC::SealedTypes], 1);
    assert_eq!(f.counts[&KC::Composables], 1);
    assert_eq!(f.counts[&KC::SuspendFunctions], 1);
    assert_eq!(f.counts[&KC::ExtensionFunctions], 1);
    assert_eq!(f.counts[&KC::NotNullAssertions], 1);
    assert_eq!(f.counts[&KC::Lateinit], 1);
    assert_eq!(f.counts[&KC::ExpectDeclarations], 1);
    assert_eq!(f.counts[&KC::ActualDeclarations], 1);
    assert_eq!(f.counts[&KC::Types], 4);
}

#[test]
fn kotlin_gradle_plugins_name_indicators_only_with_source() {
    use super::kotlin;
    use crate::report::{KotlinFacts, KotlinIndicator as KI};

    let f = kotlin::read_for_test(
        "build.gradle.kts",
        "plugins {\n    id(\"com.android.application\")\n    kotlin(\"multiplatform\")\n    id(\"io.ktor.plugin\") version \"2.3.0\"\n}\n",
    );
    assert!(!f.source);
    assert!(f.indicators.contains_key(&KI::Android));
    assert!(f.indicators.contains_key(&KI::Multiplatform));
    assert!(f.indicators.contains_key(&KI::Ktor));
    let mut facts = KotlinFacts::default();
    kotlin::fold(f, &mut facts);
    kotlin::drop_without_kotlin(&mut facts);
    assert!(facts.indicators.is_empty());
}

/// Spring Initializr's Java project has `settings.gradle.kts`: a build
/// script, not Kotlin source, so it must not keep Kotlin indicators alive.
#[test]
fn gradle_settings_and_convention_scripts_are_not_kotlin_source() {
    use super::kotlin;
    for name in [
        "settings.gradle.kts",
        "buildSrc/src/main/kotlin/conventions.gradle.kts",
        "deploy.main.kts",
    ] {
        let f = kotlin::read_for_test(name, "rootProject.name = \"demo\"\n");
        assert!(!f.source, "{name}");
    }
}

#[test]
fn rust_crates_by_use_path_and_cargo_toml_and_counts() {
    use super::rust;
    use crate::report::{RustCount as RC, RustIndicator as RI};
    let f = rust::read_for_test(
        "src/main.rs",
        "use tokio::sync::Mutex;\nuse serde::{Deserialize, Serialize};\nuse clap::Parser;\nuse acme_internal::secret;\n\
         use bevy_ecs::prelude::*;\nuse wasm_bindgen::prelude::*;\n\
         #[derive(Serialize)] struct A;\nenum B {}\ntrait C {}\nunion D { a: u8 }\n\
         #[tokio::main]\nasync fn main() {\n    let x = Some(1).unwrap();\n    let y = r.expect(\"msg\");\n\
         let z = unsafe { *p };\n    f().await;\n    axum::Router::new();\n    println!(\"{}\", q.unwrap());\n}\n\
         unsafe fn raw() {}\nunsafe impl Send for A {}\nunsafe trait T {}\n// use rocket::get;\n",
    );
    assert!(f.source);
    assert_eq!(f.indicators[&RI::Tokio], 2, "a use and an attribute path");
    assert_eq!(f.indicators[&RI::Serde], 2);
    assert_eq!(f.indicators[&RI::Clap], 1);
    assert_eq!(f.indicators[&RI::Bevy], 1);
    assert_eq!(f.indicators[&RI::WasmBindgen], 1);
    assert_eq!(f.indicators[&RI::Axum], 1);
    assert_eq!(
        f.indicators.len(),
        6,
        "an unlisted crate and a comment name nothing"
    );
    assert_eq!(f.counts[&RC::UnsafeBlocks], 1);
    assert_eq!(f.counts[&RC::UnsafeItems], 3);
    assert_eq!(f.counts[&RC::Unwraps], 1, "not inside a macro invocation");
    assert_eq!(f.counts[&RC::Expects], 1);
    assert_eq!(f.counts[&RC::AsyncFunctions], 1);
    assert_eq!(f.counts[&RC::Awaits], 1);
    assert_eq!(f.counts[&RC::Types], 5);

    let manifest = rust::read_for_test(
        "Cargo.toml",
        "[package]\nname = \"app\"\n[dependencies]\nactix-web = \"4\"\ntauri = { version = \"1\", features = [\"x\"] }\nacme-private = \"1\"\n\
         [dev-dependencies]\nrocket = \"0.5\"\n[workspace.dependencies]\nwarp = \"0.3\"\nweb-sys = \"0.3\"\n",
    );
    assert!(!manifest.source);
    for indicator in [
        RI::ActixWeb,
        RI::Tauri,
        RI::Rocket,
        RI::Warp,
        RI::WasmBindgen,
    ] {
        assert_eq!(manifest.indicators[&indicator], 1);
    }
    assert_eq!(manifest.indicators.len(), 5);
}

#[test]
fn python_imports_pick_libraries_and_count_constructs() {
    use super::python;
    use crate::report::{PythonCount as PC, PythonIndicator as PI};
    let f = python::read_for_test(
        "app/views.py",
        "from __future__ import annotations\nimport django.db.models as m\nfrom flask import Flask\n\
         import numpy as np, pandas\nfrom . import sibling\nfrom acme_internal import secret\nfrom os import *\n\
         # import celery\nS = 'import fastapi'\n\
         @app.route('/')\nasync def a():\n    await b()\n    eval('1')\n\
         class C: pass  # type: ignore\n",
    );
    assert!(f.source && !f.syntax_errors);
    for indicator in [PI::Django, PI::Flask, PI::Numpy, PI::Pandas] {
        assert_eq!(f.indicators[&indicator], 1, "{indicator:?}");
    }
    assert_eq!(f.indicators.len(), 4);
    assert_eq!(f.counts[&PC::Types], 1);
    assert_eq!(f.counts[&PC::AsyncFunctions], 1);
    assert_eq!(f.counts[&PC::Awaits], 1);
    assert_eq!(f.counts[&PC::Decorators], 1);
    assert_eq!(f.counts[&PC::WildcardImports], 1);
    assert_eq!(f.counts[&PC::FutureImports], 1);
    assert_eq!(f.counts[&PC::DynamicEvals], 1);
    assert_eq!(f.counts[&PC::TypeIgnoreComments], 1);
}

#[test]
fn python_two_statements_are_counted() {
    use super::python;
    use crate::report::PythonCount as PC;
    let f = python::read_for_test("old.py", "import six\nprint 'hi'\nexec 'x'\n");
    assert_eq!(f.counts[&PC::Python2Statements], 2);
    assert_eq!(f.indicators.len(), 1);
}

#[test]
fn python_manifests_pick_libraries_by_distribution_name() {
    use super::python;
    use crate::report::PythonIndicator as PI;
    let f = python::read_for_test(
        "requirements.txt",
        "Django>=4\nscikit-learn==1.4\napache_airflow\ninternal-thing\n",
    );
    assert!(!f.source);
    assert!(f.indicators.contains_key(&PI::Django));
    assert!(f.indicators.contains_key(&PI::ScikitLearn));
    assert!(f.indicators.contains_key(&PI::Airflow));
    assert_eq!(f.indicators.len(), 3);
    let g = python::read_for_test(
        "pyproject.toml",
        "[project]\nname='x'\ndependencies=['fastapi','Celery']\n",
    );
    assert!(g.indicators.contains_key(&PI::Fastapi) && g.indicators.contains_key(&PI::Celery));
}

#[test]
fn swift_imports_pick_frameworks_and_count_constructs() {
    use super::swift;
    use crate::report::{SwiftCount as SC, SwiftIndicator as SI};
    let f = swift::read_for_test(
        "A.swift",
        "import SwiftUI\nimport struct Alamofire.Session\nimport FirebaseAuth\nimport Foundation\n\
         // import Vapor\nactor Store {}\n@objc class V: UIView {}\nprotocol P {}\n\
         func load() async throws { let a = try! f(); let b = await g(); let c = d!; _ = (a, b, c) }\n",
    );
    assert!(!f.syntax_errors);
    for i in [SI::SwiftUi, SI::Alamofire, SI::Firebase] {
        assert!(f.indicators.contains_key(&i), "{i:?}");
    }
    assert!(!f.indicators.contains_key(&SI::Vapor));
    assert_eq!(f.counts[&SC::Types], 3);
    assert_eq!(f.counts[&SC::Actors], 1);
    assert_eq!(f.counts[&SC::ObjcAttributes], 1);
    assert_eq!(f.counts[&SC::AsyncFunctions], 1);
    assert_eq!(f.counts[&SC::Awaits], 1);
    assert_eq!(f.counts[&SC::ForceTries], 1);
    assert_eq!(f.counts[&SC::ForceUnwraps], 1);
}

#[test]
fn swift_manifest_picks_libraries_by_repository() {
    use super::swift;
    use crate::report::SwiftIndicator as SI;
    let f = swift::read_for_test(
        "Package.swift",
        "import PackageDescription\nlet p = Package(name: \"x\", dependencies: [\n\
         .package(url: \"https://github.com/vapor/vapor.git\", from: \"4.0.0\"),\n\
         .package(url: \"https://github.com/Alamofire/Alamofire\", from: \"5.0.0\")])\n",
    );
    assert!(f.indicators.contains_key(&SI::Vapor));
    assert!(f.indicators.contains_key(&SI::Alamofire));
}
