use super::files;
use crate::extract::FileInput;
use crate::report::{
    CodeLanguage as L, DynamicKind as D, GeneratorKind as G, InvisibleLogic, OrmMappingKind as O,
    QueryApi as Q, TemplateKind as T, WiringKind as W,
};

fn run(path: &str, text: &str) -> InvisibleLogic {
    let file = FileInput::for_test(path, text);
    let mut out = InvisibleLogic::default();
    files::read(&file, text, &mut out).expect("reads");
    out
}

fn dynamic(out: &InvisibleLogic, language: L, kind: D) -> u64 {
    out.dynamic_code
        .get(&language)
        .and_then(|m| m.get(&kind))
        .copied()
        .unwrap_or(0)
}

fn literals(out: &InvisibleLogic, language: L) -> u64 {
    out.embedded_sql.get(&language).map_or(0, |e| e.literals)
}

fn api(out: &InvisibleLogic, language: L, api: Q) -> u64 {
    out.embedded_sql
        .get(&language)
        .and_then(|e| e.query_apis.get(&api))
        .copied()
        .unwrap_or(0)
}

#[test]
fn java_reflection_sql_and_annotations() {
    let out = run(
        "A.java",
        r#"
import java.lang.reflect.Method;
class A {
  // Class.forName("ignored") and "SELECT * FROM comment"
  @Query("select a from B a") void q() {}
  @Select("SELECT * FROM t") void s() {}
  @Bean Object b() { return null; }
  void run(String n) throws Exception {
    Class<?> k = Class.forName("x.Y");
    Class<?> d = Class.forName("x." + n);
    Method m = k.getMethod("go", String.class);
    m.invoke(null, "a");
    k.newInstance();
    con.prepareStatement("DELETE FROM t");
    request.getMethod();
    DocumentBuilderFactory.newInstance();
  }
}
"#,
    );
    assert_eq!(dynamic(&out, L::Java, D::ClassLookup), 2);
    assert_eq!(dynamic(&out, L::Java, D::StringBuiltClassName), 1);
    assert_eq!(dynamic(&out, L::Java, D::MemberLookup), 1);
    assert_eq!(dynamic(&out, L::Java, D::MemberInvoke), 1);
    assert_eq!(dynamic(&out, L::Java, D::Instantiate), 2);
    assert_eq!(literals(&out, L::Java), 3);
    assert_eq!(api(&out, L::Java, Q::JpaQueryAnnotation), 1);
    assert_eq!(api(&out, L::Java, Q::MybatisAnnotation), 1);
    assert_eq!(api(&out, L::Java, Q::JdbcStatement), 1);
    assert_eq!(out.wiring[&W::JavaBeanMethods], 1);
}

#[test]
fn java_invoke_without_reflection_evidence_is_not_counted() {
    let out = run(
        "A.java",
        "class A { void f() { h.invoke(1); Foo.newInstance(); } }",
    );
    assert!(out.dynamic_code.is_empty());
}

#[test]
fn java_annotation_processor() {
    let out = run("P.java", "class P extends AbstractProcessor {}");
    assert_eq!(out.generators[&G::AnnotationProcessorClasses], 1);
}

#[test]
fn csharp_dapper_ef_activator_and_dynamic() {
    let out = run(
        "A.cs",
        r#"
using Dapper;
using System.Reflection;
class A {
  dynamic field;
  void M(string n) {
    var r = conn.Query<int>("SELECT Id FROM T");
    conn.Execute("UPDATE T SET a = 1");
    db.Users.FromSqlRaw("SELECT * FROM U");
    var o = Activator.CreateInstance(t);
    var t = Type.GetType(n);
    var u = Type.GetType("A.B");
    var m = t.GetMethod("X");
    m.Invoke(o, null);
    new SqlCommand("x");
    services.AddScoped<IA, A>();
    // Activator.CreateInstance(ignored)
  }
}
"#,
    );
    assert_eq!(api(&out, L::Csharp, Q::Dapper), 2);
    assert_eq!(api(&out, L::Csharp, Q::EfRawSql), 1);
    assert_eq!(api(&out, L::Csharp, Q::AdoNetCommand), 1);
    assert_eq!(literals(&out, L::Csharp), 3);
    assert_eq!(dynamic(&out, L::Csharp, D::Instantiate), 1);
    assert_eq!(dynamic(&out, L::Csharp, D::ClassLookup), 2);
    assert_eq!(dynamic(&out, L::Csharp, D::StringBuiltClassName), 1);
    assert_eq!(dynamic(&out, L::Csharp, D::MemberLookup), 1);
    assert_eq!(dynamic(&out, L::Csharp, D::MemberInvoke), 1);
    assert_eq!(dynamic(&out, L::Csharp, D::DynamicTyping), 1);
    assert_eq!(out.wiring[&W::CsharpDiRegistrations], 1);
}

#[test]
fn csharp_json_get_property_is_not_reflection() {
    let json = run(
        "A.cs",
        "using System.Text.Json;\nclass A { void M(JsonElement e, Action f) { var x = e.GetProperty(\"a\"); f.Invoke(x, null); } }",
    );
    assert_eq!(dynamic(&json, L::Csharp, D::MemberLookup), 0);
    assert_eq!(dynamic(&json, L::Csharp, D::MemberInvoke), 0);
    let typed = run(
        "B.cs",
        "class B { void M() { var p = typeof(B).GetProperty(\"a\"); } }",
    );
    assert_eq!(dynamic(&typed, L::Csharp, D::MemberLookup), 1);
}

#[test]
fn csharp_instance_assembly_get_type_counts_but_object_get_type_does_not() {
    let out = run(
        "A.cs",
        "class A { void M(Assembly asm, object o) { var a = asm.GetType(\"X.Y\"); var b = o.GetType(); var c = asm.GetType(n); } }",
    );
    assert_eq!(dynamic(&out, L::Csharp, D::ClassLookup), 2);
    assert_eq!(dynamic(&out, L::Csharp, D::StringBuiltClassName), 1);
}

#[test]
fn openapi_json_any_layout() {
    for text in [
        "{\"openapi\":\"3.0.0\",\"info\":{\"title\":\"x\"}}",
        "{\n  \"openapi\" : \"3.0.0\"\n}\n",
        "{\"info\":{},\"paths\":{},\"swagger\":\"2.0\"}",
        "\u{feff}{\"openapi\": \"3.1.0\"}",
    ] {
        assert_eq!(
            run("api.json", text).generators[&G::OpenapiDocuments],
            1,
            "{text}"
        );
    }
    for text in [
        "{\"info\":{\"openapi\":\"3.0.0\"}}",
        "{\"openapi\":true}",
        "[{\"openapi\":\"3.0.0\"}]",
        "not json",
    ] {
        assert!(
            !run("api.json", text)
                .generators
                .contains_key(&G::OpenapiDocuments),
            "{text}"
        );
    }
}

#[test]
fn csharp_execute_without_dapper_is_not_dapper() {
    let out = run("A.cs", "class A { void M() { cmd.Execute(); x.Query(); } }");
    assert_eq!(api(&out, L::Csharp, Q::Dapper), 0);
}

#[test]
fn js_eval_function_and_with() {
    let out = run(
        "a.js",
        "eval('1'); new Function('a', 'return a'); Function('x'); setTimeout('go()', 1);\n\
         setTimeout(fn, 1); page.eval('x'); with (o) { a; }\nconst q = `SELECT * FROM t`;\n// eval('no')\n",
    );
    assert_eq!(dynamic(&out, L::Js, D::CodeEval), 4);
    assert_eq!(dynamic(&out, L::Js, D::ScopeInjection), 1);
    assert_eq!(literals(&out, L::Js), 1);
}

#[test]
fn php_variable_calls_classes_pdo_and_mysqli() {
    let out = run(
        "a.php",
        r#"<?php
$f(); $o->$m(); K::$m(); $$n = 1;
new $c; new static; new Foo;
call_user_func('a'); call_user_func_array('a', []); create_function('', 'x');
eval('ignored');
$pdo = new PDO('x'); $pdo->query("SELECT * FROM t"); $pdo->prepare('UPDATE t SET a = 1');
mysqli_query($c, 'x'); pg_query($c, 'y'); strlen('a');
"#,
    );
    assert_eq!(dynamic(&out, L::Php, D::VariableCall), 3);
    assert_eq!(dynamic(&out, L::Php, D::VariableVariable), 1);
    assert_eq!(dynamic(&out, L::Php, D::Instantiate), 1);
    assert_eq!(dynamic(&out, L::Php, D::CallbackByName), 2);
    assert_eq!(dynamic(&out, L::Php, D::CreateFunction), 1);
    assert_eq!(api(&out, L::Php, Q::Pdo), 2);
    assert_eq!(api(&out, L::Php, Q::PhpDbFunction), 2);
    assert_eq!(literals(&out, L::Php), 2);
}

#[test]
fn php_query_method_without_pdo_is_not_counted() {
    let out = run("a.php", "<?php $x->query('hello'); $y->prepare();");
    assert_eq!(api(&out, L::Php, Q::Pdo), 0);
}

#[test]
fn spring_xml_is_decided_by_content() {
    let ns = r#"<beans xmlns="http://www.springframework.org/schema/beans"><bean id="a"/><bean id="b"><property name="p"/></bean></beans>"#;
    let dtd = r#"<!DOCTYPE beans PUBLIC "-//SPRING//DTD BEAN//EN" "http://www.springframework.org/dtd/spring-beans.dtd"><beans><bean id="a"/></beans>"#;
    let cdi = r#"<beans xmlns="http://xmlns.jcp.org/xml/ns/javaee"><bean/></beans>"#;
    for (path, text, files, beans) in [
        ("WEB-INF/beans.xml", ns, 1, 2),
        ("applicationContext.xml", dtd, 1, 1),
        ("dispatcher-servlet.xml", "<beans><bean/></beans>", 1, 1),
        ("WEB-INF/beans.xml", dtd, 1, 1),
        ("WEB-INF/beans.xml", "<beans/>", 0, 0),
        ("WEB-INF/beans.xml", cdi, 0, 0),
    ] {
        let out = run(path, text);
        assert_eq!(
            out.wiring.get(&W::SpringXmlFiles).copied().unwrap_or(0),
            files,
            "{path} {text}"
        );
        assert_eq!(out.wiring.get(&W::SpringBeans).copied().unwrap_or(0), beans);
    }
}

#[test]
fn web_xml_struts_and_container_config() {
    let out = run(
        "WEB-INF/web.xml",
        "<web-app><servlet/><servlet/><servlet-mapping/><filter/><filter-mapping/><listener/></web-app>",
    );
    assert_eq!(out.wiring[&W::Servlets], 2);
    assert_eq!(out.wiring[&W::ServletMappings], 1);
    assert_eq!(out.wiring[&W::Filters], 1);
    assert_eq!(out.wiring[&W::FilterMappings], 1);
    assert_eq!(out.wiring[&W::Listeners], 1);
    let out = run(
        "struts-config.xml",
        "<struts-config><action-mappings><action/><action/></action-mappings></struts-config>",
    );
    assert_eq!(out.wiring[&W::StrutsActions], 2);
    let out = run(
        "Web.config",
        "<configuration><unity><container><register/><register/></container></unity><castle><components><component/></components></castle></configuration>",
    );
    assert_eq!(out.wiring[&W::UnityRegistrations], 2);
    assert_eq!(out.wiring[&W::CastleComponents], 1);
}

#[test]
fn orm_mapping_files() {
    let out = run(
        "A.hbm.xml",
        "<hibernate-mapping><class/></hibernate-mapping>",
    );
    assert_eq!(out.orm_mappings[&O::HibernateMappingFiles], 1);
    let out = run("orm.xml", "<entity-mappings/>");
    assert_eq!(out.orm_mappings[&O::JpaOrmFiles], 1);
    let out = run(
        "UserMapper.xml",
        "<mapper namespace=\"x\"><select/><insert/><sql/><update/></mapper>",
    );
    assert_eq!(out.orm_mappings[&O::MybatisMapperFiles], 1);
    assert_eq!(out.orm_mappings[&O::MybatisStatements], 3);
    let out = run("m.edmx", "<Edmx/>");
    assert_eq!(out.orm_mappings[&O::EdmxFiles], 1);
}

#[test]
fn templates_and_razor_blocks() {
    let out = run(
        "Index.cshtml",
        "@{ var a = 1; }\n@@{ not }\n@* @{ hidden } *@\n@code { int x; }\n@functions{ }\n<p>@a</p>",
    );
    assert_eq!(out.templates[&T::RazorCodeBlocks], 3);
    let out = run("a.html", "<p th:text=\"${x}\"></p>");
    assert_eq!(out.templates[&T::ThymeleafFiles], 1);
    let out = run("a.html", "<p>text</p>");
    assert!(out.templates.is_empty());
    for (path, kind) in [
        ("a.ftl", T::FreemarkerFiles),
        ("a.vm", T::VelocityFiles),
        ("a.twig", T::TwigFiles),
        ("a.tpl", T::SmartyFiles),
        ("a.hbs", T::HandlebarsFiles),
        ("a.ejs", T::EjsFiles),
        ("a.mustache", T::MustacheFiles),
        ("a.blade.php", T::LaravelViewFiles),
        ("a.phtml", T::PhpTemplateFiles),
        ("views/a.php", T::PhpTemplateFiles),
    ] {
        assert_eq!(run(path, "<?php ?>").templates[&kind], 1, "{path}");
    }
}

#[test]
fn generators_inputs_and_outputs() {
    let out = run("a.proto", "service A {\n}\n// service B {\nservice C {}\n");
    assert_eq!(out.generators[&G::ProtoFiles], 1);
    assert_eq!(out.generators[&G::GrpcServices], 2);
    assert_eq!(
        run("a.tt", "<#@ template #>").generators[&G::T4Templates],
        1
    );
    assert_eq!(run("a.wsdl", "<d/>").generators[&G::WsdlFiles], 1);
    assert_eq!(
        run("openapitools.json", "{}").generators[&G::OpenapiGeneratorConfigs],
        1
    );
    assert_eq!(
        run("api.yaml", "openapi: 3.0.1\ninfo: {}\n").generators[&G::OpenapiDocuments],
        1
    );
    assert_eq!(
        run("api.json", "{\n  \"swagger\": \"2.0\"\n}\n").generators[&G::OpenapiDocuments],
        1
    );
    assert!(run("package.json", "{\n  \"name\": \"x\"\n}\n")
        .generators
        .is_empty());
    assert_eq!(
        run("gen.xml", "<generatorConfiguration/>").generators[&G::MybatisGeneratorConfigs],
        1
    );
    assert_eq!(
        run("javax.annotation.processing.Processor", "a.B\n# c\n\nd.E\n").generators
            [&G::AnnotationProcessorRegistrations],
        2
    );
    assert_eq!(
        run(
            "A.java",
            "// This file was generated by the JavaTM Architecture for XML Binding\nclass A {}"
        )
        .generators[&G::JaxbOutput],
        1
    );
}

#[test]
fn the_output_holds_no_text_from_the_input() {
    let out = run(
        "SecretTable.java",
        "class SecretClass { void m() { con.prepareStatement(\"SELECT secret_col FROM secret_table\"); Class.forName(\"com.secret.Klass\"); } }",
    );
    let debug = format!("{out:?}").to_lowercase();
    for word in ["secret", "klass", "col"] {
        assert!(!debug.contains(word), "{word} in {debug}");
    }
}
