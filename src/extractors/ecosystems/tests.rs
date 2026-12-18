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
