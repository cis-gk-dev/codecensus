//! Touchpoints in configuration: `.properties`, YAML, `.env`, JSON
//! (`appsettings.json`) and XML (`web.config`, Spring, `persistence.xml`).
//!
//! Every file is read as pairs of a key and a value. The key is counted only
//! when it is a row of the allowlist in `names`. The value is sorted by
//! `names::value_hits` into a kind and dropped: a connection string with a
//! user, a password and an internal host reduces to `mysql`.

use roxmltree::Node;
use serde_json::Value;

use crate::extract::FileInput;
use crate::extractors::manifests::xml;
use crate::report::{ProtocolKind, ScheduleKind, WebServiceKind};

use super::names::{
    config_key, driver_hit, is_connection_strings_section, name_hits, provider_hit, value_hits,
    Hit, Lang, Reads,
};
use super::Seen;
use crate::extractors::yaml;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Properties,
    Yaml,
    Env,
    Json,
    Xml,
    Crontab,
}

pub(super) fn kind(file: &FileInput) -> Option<Kind> {
    let name = file.name_lowercase();
    if name == "crontab" || file.has_extension("cron") || file.has_extension("crontab") {
        return Some(Kind::Crontab);
    }
    if file.has_extension("properties") {
        return Some(Kind::Properties);
    }
    if file.has_extension("yml") || file.has_extension("yaml") {
        return Some(Kind::Yaml);
    }
    if name == ".env" || name.starts_with(".env.") || name.ends_with(".env") {
        return Some(Kind::Env);
    }
    if (name.starts_with("appsettings") && name.ends_with(".json")) || name == "local.settings.json"
    {
        return Some(Kind::Json);
    }
    if (file.has_extension("xml") && name != "pom.xml") || file.has_extension("config") {
        return Some(Kind::Xml);
    }
    None
}

pub(super) fn read(kind: Kind, text: &str, seen: &mut Seen) {
    match kind {
        Kind::Crontab => {
            seen.line = 1;
            seen.use_of(Hit::Sched(ScheduleKind::Crontab));
        }
        Kind::Properties => lines(text, seen, true),
        Kind::Env => lines(text, seen, false),
        Kind::Yaml => {
            for entry in yaml::entries(text) {
                seen.line = entry.line;
                pair(&entry.path, &entry.value, seen);
            }
        }
        Kind::Json => {
            if let Ok(value) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
                json(&value, "", false, 1, text, seen);
            }
        }
        Kind::Xml => xml_config(text, seen),
    }
}

/// One key and value. The key is counted when allowlisted; the value is read
/// for a kind.
fn pair(key: &str, value: &str, seen: &mut Seen) {
    if let Some((allowed, reads)) = config_key(key) {
        seen.key(allowed);
        let hit = match reads {
            Reads::Driver => driver_hit(value),
            Reads::Activemq if value.trim().to_ascii_lowercase().starts_with("tcp://") => {
                Some(Hit::Queue(crate::report::QueueKind::Activemq))
            }
            _ => None,
        };
        if let Some(hit) = hit {
            seen.use_of(hit);
        }
    }
    for hit in value_hits(value) {
        seen.use_of(hit);
    }
}

fn lines(text: &str, seen: &mut Seen, properties: bool) {
    for (index, raw) in text.lines().enumerate() {
        seen.line = index as u64 + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with(['#', '!', ';']) {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        let split = if properties {
            line.find(['=', ':'])
        } else {
            line.find('=')
        };
        let Some(at) = split else {
            continue;
        };
        let value = line[at + 1..].trim().trim_matches(['"', '\'']);
        pair(line[..at].trim(), value, seen);
    }
}

/// JSON: every string leaf is a pair keyed by its path. Under a
/// `ConnectionStrings` object every string is a connection string.
/// The 1-based line of the first line naming `key` (or `value`) in JSON text.
fn json_line(source: &str, key: &str, value: &str) -> u64 {
    let needle = format!("\"{key}\"");
    source
        .lines()
        .position(|line| line.contains(&needle))
        .or_else(|| {
            let needle = format!("\"{value}\"");
            source.lines().position(|line| line.contains(&needle))
        })
        .map_or(1, |index| index as u64 + 1)
}

fn json(
    value: &Value,
    path: &str,
    in_connection_strings: bool,
    line: u64,
    source: &str,
    seen: &mut Seen,
) {
    seen.line = line;
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                let child_line = json_line(source, key, "");
                json(
                    child,
                    &child_path,
                    in_connection_strings || is_connection_strings_section(key),
                    child_line,
                    source,
                    seen,
                );
            }
        }
        Value::Array(items) => {
            for item in items {
                json(item, path, in_connection_strings, line, source, seen);
            }
        }
        Value::String(text) if in_connection_strings => {
            seen.line = line;
            seen.key(crate::report::ConfigKey::ConnectionString);
            let hits = value_hits(text);
            if hits.is_empty() {
                seen.use_of(Hit::Db(crate::report::DatabaseKind::Other));
            }
            for hit in hits {
                seen.use_of(hit);
            }
        }
        Value::String(text) => {
            seen.line = json_line(source, path.rsplit('.').next().unwrap_or(path), text);
            pair(path, text, seen);
        }
        _ => {}
    }
}

const XML_MARKERS: &[&str] = &[
    "jdbc",
    "connectionString",
    "mit/task",
    "job-scheduling-data",
    "schema/batch",
    "<property",
    "<bean",
    "mailSettings",
    "serviceModel",
    "<Resource",
    "<add ",
];

fn line_at(source: &str, offset: usize) -> u64 {
    1 + source[..offset.min(source.len())]
        .bytes()
        .filter(|&byte| byte == b'\n')
        .count() as u64
}

fn node_line(source: &str, node: &Node<'_, '_>) -> u64 {
    line_at(source, node.range().start)
}

fn xml_config(text: &str, seen: &mut Seen) {
    if !XML_MARKERS.iter().any(|marker| text.contains(marker)) {
        return;
    }
    let Some(doc) = xml::parse(text) else {
        return;
    };
    let root = doc.root_element();
    let namespace = root.tag_name().namespace().unwrap_or("");
    let root_line = node_line(text, &root);
    seen.line = root_line;
    if root.tag_name().name() == "Task" && namespace.contains("windows/2004/02/mit/task") {
        seen.use_of(Hit::Sched(ScheduleKind::WindowsTask));
    }
    if root.tag_name().name() == "job-scheduling-data" {
        seen.use_of(Hit::Sched(ScheduleKind::Quartz));
    }
    let mut batch = false;
    for node in doc.descendants().filter(Node::is_element) {
        batch |= node.tag_name().namespace() == Some("http://www.springframework.org/schema/batch");
        element(text, node, seen);
    }
    if batch {
        seen.use_of(Hit::Sched(ScheduleKind::SpringBatch));
    }
}

fn attribute<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name().eq_ignore_ascii_case(name))
        .map(|a| a.value())
}

fn text_of(node: Node<'_, '_>) -> Option<String> {
    let text = node.text()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn parent_is(node: Node<'_, '_>, name: &str) -> bool {
    node.parent()
        .is_some_and(|p| p.is_element() && p.tag_name().name().eq_ignore_ascii_case(name))
}

fn element(source: &str, node: Node<'_, '_>, seen: &mut Seen) {
    seen.line = node_line(source, &node);
    let tag = node.tag_name().name();
    if tag == "add" && parent_is(node, "connectionStrings") {
        connection_string(source, node, seen);
        return;
    }
    if tag == "add" && parent_is(node, "appSettings") {
        if let Some(key) = attribute(node, "key") {
            pair(key, attribute(node, "value").unwrap_or(""), seen);
        }
        return;
    }
    if tag == "smtp" && parent_is(node, "mailSettings") {
        seen.use_of(Hit::Proto(ProtocolKind::Smtp));
    }
    if tag == "endpoint" && parent_is(node, "client") {
        seen.use_of(Hit::Web(WebServiceKind::SoapApi));
    }
    if tag == "property" {
        if let Some(name) = attribute(node, "name") {
            let value = attribute(node, "value")
                .map(str::to_string)
                .or_else(|| text_of(node))
                .unwrap_or_default();
            if let Some((allowed, reads)) = config_key(name) {
                seen.key(allowed);
                if reads == Reads::Driver {
                    if let Some(hit) = driver_hit(&value) {
                        seen.use_of(hit);
                    }
                }
            }
        }
    }
    for attr in node.attributes() {
        if attr.name().eq_ignore_ascii_case("class") {
            for hit in name_hits(Lang::Java, attr.value()) {
                seen.import_of(hit);
            }
        }
        for hit in value_hits(attr.value()) {
            seen.use_of(hit);
        }
    }
    if let Some(body) = text_of(node) {
        for hit in value_hits(&body) {
            seen.use_of(hit);
        }
    }
}

/// A `web.config` or `app.config` connection string: the provider decides the
/// kind, else the string's shape, else `other`.
fn connection_string(source: &str, node: Node<'_, '_>, seen: &mut Seen) {
    seen.line = node_line(source, &node);
    seen.key(crate::report::ConfigKey::ConnectionString);
    let provider = attribute(node, "providerName").map(provider_hit);
    let by_provider = provider.filter(|h| *h != Hit::Db(crate::report::DatabaseKind::Other));
    let from_text = attribute(node, "connectionString").map(value_hits);
    let hit = by_provider
        .or_else(|| from_text.and_then(|hits| hits.into_iter().next()))
        .unwrap_or(Hit::Db(crate::report::DatabaseKind::Other));
    seen.use_of(hit);
}

#[cfg(test)]
mod tests {
    use super::{read, Kind};
    use crate::extractors::touchpoints::names::Hit;
    use crate::extractors::touchpoints::Seen;
    use crate::report::DatabaseKind;

    fn kinds(kind: Kind, text: &str) -> Seen {
        let mut seen = Seen::default();
        read(kind, text, &mut seen);
        seen
    }

    #[test]
    fn properties_count_the_allowlisted_key_and_sort_the_value() {
        let seen = kinds(
            Kind::Properties,
            "# jdbc:oracle:thin:@x\nspring.datasource.url=jdbc:mysql://secret-host:3306/billingdb\n\
             spring.datasource.password=hunter2\ninternal.billing.key=abc\n",
        );
        assert_eq!(seen.uses.get(&Hit::Db(DatabaseKind::Mysql)), Some(&1));
        assert_eq!(seen.uses.len(), 1);
        assert_eq!(seen.keys.len(), 2);
    }

    #[test]
    fn env_files_read_driver_names_and_urls() {
        let seen = kinds(
            Kind::Env,
            "DB_CONNECTION=pgsql\nexport REDIS_URL=\"redis://:pw@cache.internal:6379\"\nAPP_NAME=x\n",
        );
        assert_eq!(seen.uses.get(&Hit::Db(DatabaseKind::Postgresql)), Some(&1));
        assert_eq!(seen.uses.get(&Hit::Db(DatabaseKind::Redis)), Some(&1));
    }

    #[test]
    fn web_config_provider_decides_and_unknown_is_other() {
        let seen = kinds(
            Kind::Xml,
            "<configuration><connectionStrings>\
             <add name=\"a\" connectionString=\"Server=h;Database=x;User Id=u;Password=p\" providerName=\"System.Data.SqlClient\"/>\
             <add name=\"b\" connectionString=\"weird\"/></connectionStrings></configuration>",
        );
        assert_eq!(seen.uses.get(&Hit::Db(DatabaseKind::SqlServer)), Some(&1));
        assert_eq!(seen.uses.get(&Hit::Db(DatabaseKind::Other)), Some(&1));
    }

    #[test]
    fn json_connection_strings_section_is_read_whatever_the_name() {
        let seen = kinds(
            Kind::Json,
            "{\"ConnectionStrings\":{\"Main\":\"Host=h;Database=d;Username=u;Password=p\"},\"Logging\":{\"x\":\"mongodb://h\"}}",
        );
        assert_eq!(seen.uses.get(&Hit::Db(DatabaseKind::Postgresql)), Some(&1));
        assert_eq!(seen.uses.get(&Hit::Db(DatabaseKind::Mongodb)), Some(&1));
    }

    #[test]
    fn spring_xml_class_names_are_imports() {
        let seen = kinds(
            Kind::Xml,
            "<beans xmlns=\"http://www.springframework.org/schema/beans\"><bean class=\"org.apache.activemq.ActiveMQConnectionFactory\"/>\
             <bean><property name=\"url\" value=\"jdbc:h2:mem:x\"/></bean></beans>",
        );
        assert!(seen
            .imports
            .contains(&Hit::Queue(crate::report::QueueKind::Activemq)));
        assert_eq!(seen.uses.get(&Hit::Db(DatabaseKind::H2)), Some(&1));
    }
}
