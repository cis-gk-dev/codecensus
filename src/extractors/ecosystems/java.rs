//! Java: source (imports and annotations), JSP and Facelets, and the XML
//! descriptors and configs of frameworks and application servers.

use tree_sitter::Node;

use super::markup::{blocks, Xml};
use super::ml;
use crate::extract::{Failure, FileInput};
use crate::extractors::parse::syntax_tree;
use crate::report::{JavaAnnotation, JavaCount, JavaIndicator, JavaNamespace};

pub(super) type Found = super::Found<JavaIndicator, JavaAnnotation, JavaNamespace, JavaCount>;

const JSP_EXTENSIONS: &[&str] = &["jsp", "jspx", "jspf"];

pub(super) fn wants(file: &FileInput) -> bool {
    is_source(file)
        || file.has_extension("xml")
        || file.has_extension("xhtml")
        || JSP_EXTENSIONS.iter().any(|e| file.has_extension(e))
}

fn is_source(file: &FileInput) -> bool {
    file.has_extension("java")
}

pub(super) fn read(file: &FileInput, text: &str) -> Result<Found, Failure> {
    let mut found = Found::new(is_source(file));
    if is_source(file) {
        read_source(file, text, &mut found)?;
    } else if file.has_extension("xml") {
        read_xml(file, text, &mut found);
    } else if file.has_extension("xhtml") {
        found.count(JavaCount::XhtmlFiles, 1);
        if ["java.sun.com/jsf", "xmlns.jcp.org/jsf", "jakarta.faces"]
            .iter()
            .any(|marker| text.contains(marker))
        {
            found.present(JavaIndicator::Jsf);
        }
    } else {
        found.count(JavaCount::JspFiles, 1);
        let b = blocks(text);
        found.count(JavaCount::JspScriptlets, b.code);
        found.count(JavaCount::JspExpressions, b.expressions);
        found.count(JavaCount::JspDeclarations, b.declarations);
        found.count(JavaCount::JspDirectives, b.directives);
        found.present(JavaIndicator::Servlet);
    }
    Ok(found)
}

fn read_source(file: &FileInput, text: &str, found: &mut Found) -> Result<(), Failure> {
    let grammar = tree_sitter_java::LANGUAGE.into();
    let tree = syntax_tree(file, &grammar).ok_or_else(Failure::parse)?;
    found.syntax_errors = tree.root_node().has_error();
    walk(tree.root_node(), text.as_bytes(), found);
    Ok(())
}

fn walk(root: Node<'_>, source: &[u8], found: &mut Found) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "import_declaration" => {
                if let Some(path) = import_path(node, source) {
                    import(&path, found);
                }
                continue;
            }
            "marker_annotation" | "annotation" => {
                if let Some(name) = node.child_by_field_name("name") {
                    let name = name.utf8_text(source).unwrap_or("");
                    found.annotate(annotation(name.rsplit('.').next().unwrap_or(name).trim()));
                }
            }
            _ => {}
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
}

/// `a.b.C` from `import static a.b.C.*;`, whitespace and `static` removed.
fn import_path(node: Node<'_>, source: &[u8]) -> Option<String> {
    let text = node.utf8_text(source).ok()?;
    let body = text.trim().strip_prefix("import")?.trim_start();
    let body = body.strip_prefix("static").map_or(body, |rest| {
        if rest.starts_with(char::is_whitespace) {
            rest
        } else {
            body
        }
    });
    Some(
        body.trim_end_matches(';')
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect(),
    )
}

/// `javax.*` packages (whole subtrees) that Jakarta EE renamed to `jakarta.*`.
const JAVAX_EE_PACKAGES: &[&str] = &[
    "servlet",
    "persistence",
    "ejb",
    "faces",
    "ws.rs",
    "jws",
    "xml.ws",
    "xml.bind",
    "xml.soap",
    "inject",
    "mvc",
    "enterprise",
    "validation",
    "transaction",
    "jms",
    "mail",
    "websocket",
    "json",
    "el",
    "batch",
    "resource",
    "activation",
    "security.auth.message",
    "security.enterprise",
    "security.jacc",
    "interceptor",
    "decorator",
    "annotation.security",
    "annotation.sql",
];

/// Classes of `javax.annotation` that moved. The rest of that package is
/// JSR-305 (`Nullable`, `meta`, `concurrent`, ...) and `processing` is the JDK.
/// A wildcard `import javax.annotation.*;` names no class, so it does not count
/// (it still counts as `javax`); `javax.annotation.security.*` and `.sql.*` do.
const JAVAX_EE_ANNOTATIONS: &[&str] = &[
    "PostConstruct",
    "PreDestroy",
    "Resource",
    "Resources",
    "Generated",
    "Priority",
    "ManagedBean",
];

/// Subtrees of a moved package that stayed in the JDK.
const JAVAX_SE_PACKAGES: &[&str] = &["transaction.xa"];

/// Whether `rest` (an import path after `javax.`) names something that moved
/// to `jakarta.*`.
fn is_javax_ee(rest: &str) -> bool {
    if JAVAX_SE_PACKAGES.iter().any(|p| has_prefix(rest, p)) {
        return false;
    }
    JAVAX_EE_PACKAGES.iter().any(|p| has_prefix(rest, p))
        || JAVAX_EE_ANNOTATIONS
            .iter()
            .any(|c| rest.strip_prefix("annotation.") == Some(c))
}

fn has_prefix(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

fn import(path: &str, found: &mut Found) {
    found.ml(ml::jvm(path));
    if let Some(rest) = path.strip_prefix("javax.") {
        found.namespace(JavaNamespace::Javax);
        if is_javax_ee(rest) {
            found.namespace(JavaNamespace::JavaxEe);
        }
    } else if path.starts_with("jakarta.") {
        found.namespace(JavaNamespace::Jakarta);
    }
    // `javax.x` and `jakarta.x` name the same API.
    let api = path
        .strip_prefix("javax.")
        .or_else(|| path.strip_prefix("jakarta."));
    let indicator = if has_prefix(path, "org.springframework.boot") {
        Some(JavaIndicator::SpringBoot)
    } else if has_prefix(path, "org.springframework") {
        Some(JavaIndicator::SpringFramework)
    } else if has_prefix(path, "org.apache.struts2") || has_prefix(path, "com.opensymphony.xwork2")
    {
        Some(JavaIndicator::Struts2)
    } else if has_prefix(path, "org.apache.struts") {
        Some(JavaIndicator::Struts1)
    } else if has_prefix(path, "org.hibernate") {
        Some(JavaIndicator::Hibernate)
    } else if has_prefix(path, "org.apache.ibatis") || has_prefix(path, "org.mybatis") {
        Some(JavaIndicator::MyBatis)
    } else if has_prefix(path, "lombok") {
        Some(JavaIndicator::Lombok)
    } else if has_prefix(path, "android") || has_prefix(path, "androidx") {
        Some(JavaIndicator::Android)
    } else if let Some(api) = api {
        let is = |prefix: &str| has_prefix(api, prefix);
        if is("faces") {
            Some(JavaIndicator::Jsf)
        } else if is("ejb") {
            Some(JavaIndicator::Ejb)
        } else if is("servlet") {
            Some(JavaIndicator::Servlet)
        } else if is("persistence") {
            Some(JavaIndicator::Jpa)
        } else if is("enterprise") {
            // `javax.inject` alone is also Dagger and Guice, so it is no CDI sign.
            Some(JavaIndicator::Cdi)
        } else if is("ws.rs") {
            Some(JavaIndicator::JaxRs)
        } else {
            None
        }
    } else {
        None
    };
    if let Some(indicator) = indicator {
        found.evidence(indicator, 1);
    }
}

fn annotation(name: &str) -> JavaAnnotation {
    use JavaAnnotation as A;
    match name {
        "Override" => A::Override,
        "Deprecated" => A::Deprecated,
        "SuppressWarnings" => A::SuppressWarnings,
        "FunctionalInterface" => A::FunctionalInterface,
        "Controller" => A::Controller,
        "RestController" => A::RestController,
        "Service" => A::Service,
        "Repository" => A::Repository,
        "Component" => A::Component,
        "Configuration" => A::Configuration,
        "Bean" => A::Bean,
        "Autowired" => A::Autowired,
        "Inject" => A::Inject,
        "Resource" => A::Resource,
        "Qualifier" => A::Qualifier,
        "Value" => A::Value,
        "Profile" => A::Profile,
        "SpringBootApplication" => A::SpringBootApplication,
        "RequestMapping" => A::RequestMapping,
        "GetMapping" | "PostMapping" | "PutMapping" | "DeleteMapping" | "PatchMapping" => {
            A::MethodMapping
        }
        "Transactional" => A::Transactional,
        "Entity" => A::Entity,
        "Table" => A::Table,
        "Column" => A::Column,
        "Id" => A::Id,
        "GeneratedValue" => A::GeneratedValue,
        "OneToMany" => A::OneToMany,
        "ManyToOne" => A::ManyToOne,
        "ManyToMany" => A::ManyToMany,
        "OneToOne" => A::OneToOne,
        "NamedQuery" => A::NamedQuery,
        "Stateless" => A::Stateless,
        "Stateful" => A::Stateful,
        "Singleton" => A::Singleton,
        "MessageDriven" => A::MessageDriven,
        "EJB" => A::Ejb,
        "Local" => A::Local,
        "Remote" => A::Remote,
        "WebServlet" => A::WebServlet,
        "WebFilter" => A::WebFilter,
        "WebListener" => A::WebListener,
        "WebService" => A::WebService,
        "Path" => A::Path,
        "Named" => A::Named,
        "ManagedBean" => A::ManagedBean,
        "RequestScoped" => A::RequestScoped,
        "SessionScoped" => A::SessionScoped,
        "ApplicationScoped" => A::ApplicationScoped,
        "ViewScoped" => A::ViewScoped,
        "Mapper" => A::Mapper,
        "Select" => A::Select,
        "Insert" => A::Insert,
        "Update" => A::Update,
        "Delete" => A::Delete,
        "Param" => A::Param,
        "Data" => A::Data,
        "Getter" => A::Getter,
        "Setter" => A::Setter,
        "Builder" => A::Builder,
        "NoArgsConstructor" => A::NoArgsConstructor,
        "AllArgsConstructor" => A::AllArgsConstructor,
        "RequiredArgsConstructor" => A::RequiredArgsConstructor,
        "Slf4j" => A::Slf4j,
        "Test" => A::Test,
        _ => A::Other,
    }
}

/// What a config file's name says, lowercase.
fn indicator_by_name(name: &str, in_meta_inf: bool) -> Option<JavaIndicator> {
    use JavaIndicator as I;
    Some(match name {
        "web.xml" | "web-fragment.xml" => I::WebXml,
        "ejb-jar.xml" => I::Ejb,
        "application.xml" if in_meta_inf => I::ApplicationXml,
        "persistence.xml" | "orm.xml" => I::Jpa,
        "faces-config.xml" => I::Jsf,
        "struts-config.xml" => I::Struts1,
        "struts.xml" | "struts-plugin.xml" => I::Struts2,
        "hibernate.cfg.xml" => I::Hibernate,
        "mybatis-config.xml" => I::MyBatis,
        "jboss-deployment-structure.xml" => I::Wildfly,
        "context.xml" if in_meta_inf => I::TomcatContext,
        n if n.ends_with(".hbm.xml") => I::Hibernate,
        n if n.starts_with("applicationcontext") => I::SpringXml,
        n if n.starts_with("weblogic") => I::Weblogic,
        n if n.starts_with("wildfly") => I::Wildfly,
        n if n.starts_with("jboss") => I::Jboss,
        n if n.starts_with("ibm-") => I::Websphere,
        n if n.starts_with("glassfish") || n.starts_with("sun-") => I::Glassfish,
        _ => return None,
    })
}

fn is_cdi_namespace(namespace: &str) -> bool {
    ["javaee", "jakarta", "jcp.org"]
        .iter()
        .any(|n| namespace.contains(n))
}

fn is_spring_beans(namespace: &str, text: &str) -> bool {
    namespace.contains("springframework.org")
        || text.contains("//SPRING//DTD")
        || text.contains("springframework.org/dtd")
}

/// The one decision for CDI's descriptor versus Spring's bean file, for any
/// file named `beans.xml` or with a `<beans>` root. Content wins: a Spring
/// namespace or DTD is Spring XML, a Java EE or Jakarta namespace is CDI.
/// Otherwise the name decides: `beans.xml` is CDI, any other file is Spring XML.
fn beans_indicator(name: &str, xml: Option<&Xml<'_>>, text: &str) -> Option<JavaIndicator> {
    let named = name == "beans.xml";
    let root_is_beans = xml.is_some_and(|x| x.root() == "beans");
    if !named && !root_is_beans {
        return None;
    }
    let namespace = xml.map_or("", Xml::root_namespace);
    Some(if is_spring_beans(namespace, text) {
        JavaIndicator::SpringXml
    } else if is_cdi_namespace(namespace) || named {
        JavaIndicator::Cdi
    } else {
        JavaIndicator::SpringXml
    })
}

/// What a config file's root element says.
fn indicator_by_root(xml: &Xml<'_>) -> Option<JavaIndicator> {
    use JavaIndicator as I;
    Some(match xml.root() {
        "mapper" => I::MyBatis,
        "hibernate-mapping" | "hibernate-configuration" => I::Hibernate,
        "persistence" | "entity-mappings" => I::Jpa,
        "web-app" | "web-fragment" => I::WebXml,
        "ejb-jar" => I::Ejb,
        "faces-config" => I::Jsf,
        "struts-config" => I::Struts1,
        "struts" => I::Struts2,
        "weblogic-web-app" | "weblogic-ejb-jar" | "weblogic-application" => I::Weblogic,
        "jboss-web" | "jboss-app" | "jboss" => I::Jboss,
        "jboss-deployment-structure" => I::Wildfly,
        "glassfish-web-app" | "sun-web-app" | "glassfish-ejb-jar" | "sun-ejb-jar" => I::Glassfish,
        _ => return None,
    })
}

fn read_xml(file: &FileInput, text: &str, found: &mut Found) {
    let name = file.name_lowercase();
    let in_meta_inf = file.in_dir("META-INF");
    let xml = Xml::parse(text);
    let by_beans = beans_indicator(&name, xml.as_ref(), text);
    let by_root = xml.as_ref().and_then(indicator_by_root);
    // `applicationContext*.xml` is named for Spring, but content decides.
    let by_name = indicator_by_name(&name, in_meta_inf).filter(|_| by_beans.is_none());
    let application = name == "application.xml"
        && in_meta_inf
        && xml.as_ref().is_none_or(|x| x.root() == "application");
    for indicator in [by_beans, by_root, by_name].into_iter().flatten() {
        // `application.xml` outside an EAR layout is not a descriptor.
        if indicator == JavaIndicator::ApplicationXml && !application {
            continue;
        }
        found.present(indicator);
    }
}

#[cfg(test)]
pub(super) fn read_for_test(path: &str, text: &str) -> Found {
    let file = FileInput::for_test(path, text);
    read(&file, text).expect("reads")
}
