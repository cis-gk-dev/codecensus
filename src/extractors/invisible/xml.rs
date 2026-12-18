//! Config and mapping files read as XML: wiring, ORM mappings and generator
//! inputs. Only element names and the root are read; no attribute value and no
//! text leaves the module.
//!
//! A file is decided by content first, so a Spring context named `beans.xml`
//! is Spring and a CDI `beans.xml` is not. The namespace-less `<beans>` that
//! old Spring DTDs give is Spring unless the file is named `beans.xml` and has
//! no Spring DTD.

use roxmltree::{Document, Node};

use super::Counts;
use crate::extractors::manifests::xml;
use crate::report::{GeneratorKind, InvisibleLogic, OrmMappingKind, WiringKind};

/// File facts the XML alone does not carry.
pub(super) struct Name {
    pub lower: String,
}

/// Reads one XML file. `by_name` says the name already gave the kind (a
/// `.hbm.xml`), so the root does not count it a second time.
pub(super) fn read(text: &str, name: &Name, out: &mut InvisibleLogic) {
    let Some(doc) = xml::parse(text) else {
        return;
    };
    let root = doc.root_element();
    let local = root.tag_name().name();
    let namespace = root.tag_name().namespace().unwrap_or("");
    match local {
        "beans" => spring(&doc, text, name, namespace, out),
        "struts-config" => {
            out.wiring(WiringKind::StrutsConfigFiles, 1);
            out.wiring(WiringKind::StrutsActions, count(&doc, "action"));
        }
        "struts" => {
            out.wiring(WiringKind::StrutsConfigFiles, 1);
            out.wiring(WiringKind::StrutsActions, count(&doc, "action"));
        }
        "web-app" if name.lower == "web.xml" => web_app(root, out),
        "hibernate-mapping" if !name.lower.ends_with(".hbm.xml") => {
            out.orm(OrmMappingKind::HibernateMappingFiles, 1);
        }
        "entity-mappings" if name.lower != "orm.xml" => {
            out.orm(OrmMappingKind::JpaOrmFiles, 1);
        }
        "mapper" if root.attribute("namespace").is_some() => {
            out.orm(OrmMappingKind::MybatisMapperFiles, 1);
            let statements = root
                .children()
                .filter(|c| {
                    c.is_element()
                        && matches!(
                            c.tag_name().name(),
                            "select" | "insert" | "update" | "delete"
                        )
                })
                .count() as u64;
            out.orm(OrmMappingKind::MybatisStatements, statements);
        }
        "generatorConfiguration" => out.generator(GeneratorKind::MybatisGeneratorConfigs, 1),
        "bindings" if namespace.contains("jaxb") && !name.lower.ends_with(".xjb") => {
            out.generator(GeneratorKind::JaxbBindings, 1);
        }
        _ => {}
    }
    containers(&doc, out);
}

fn count(doc: &Document<'_>, element: &str) -> u64 {
    doc.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == element)
        .count() as u64
}

fn spring(doc: &Document<'_>, text: &str, name: &Name, namespace: &str, out: &mut InvisibleLogic) {
    let spring_namespace = namespace.contains("springframework");
    let spring_dtd = text.contains("spring-beans");
    let is_spring =
        spring_namespace || spring_dtd || (namespace.is_empty() && name.lower != "beans.xml");
    if !is_spring {
        return;
    }
    out.wiring(WiringKind::SpringXmlFiles, 1);
    let beans = doc
        .descendants()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "bean"
                && n.tag_name().namespace().unwrap_or("") == namespace
        })
        .count() as u64;
    out.wiring(WiringKind::SpringBeans, beans);
}

fn web_app(root: Node<'_, '_>, out: &mut InvisibleLogic) {
    for child in root.children().filter(Node::is_element) {
        let kind = match child.tag_name().name() {
            "servlet" => WiringKind::Servlets,
            "servlet-mapping" => WiringKind::ServletMappings,
            "filter" => WiringKind::Filters,
            "filter-mapping" => WiringKind::FilterMappings,
            "listener" => WiringKind::Listeners,
            _ => continue,
        };
        out.wiring(kind, 1);
    }
}

/// Unity, Castle Windsor and Autofac sections, anywhere in a config file.
fn containers(doc: &Document<'_>, out: &mut InvisibleLogic) {
    for section in doc.descendants().filter(Node::is_element) {
        let (kind, child) = match section.tag_name().name() {
            "unity" => (WiringKind::UnityRegistrations, "register"),
            "castle" => (WiringKind::CastleComponents, "component"),
            "autofac" => (WiringKind::AutofacComponents, "component"),
            _ => continue,
        };
        let n = section
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == child)
            .count() as u64;
        out.wiring(kind, n);
    }
}
