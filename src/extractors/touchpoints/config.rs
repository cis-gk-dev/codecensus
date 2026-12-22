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
use crate::extractors::component::LineStarts;
use crate::extractors::jsonc::strip_jsonc;
use crate::extractors::manifests::xml;
use crate::report::{ProtocolKind, ScheduleKind, WebServiceKind};

use super::lines::QuotedLines;
use super::names::{
    config_key, driver_hit, is_connection_strings_section, name_hits, provider_hit, value_hits,
    Hit, Lang, Reads,
};
use super::{hosts, scope, Seen};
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

/// What the values of a configuration file may show besides a kind.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Extras {
    /// External hosts of URL values.
    pub hosts: bool,
    /// Cron-shaped values.
    pub crons: bool,
}

/// Hosts and crons count in configuration only: not in test files, content
/// YAML, CI files or Kubernetes manifests, whose schedules have kinds of
/// their own.
pub(super) fn wanted(file: &FileInput, kind: Kind, text: &str, is_ci: bool) -> Extras {
    if is_ci || scope::is_test(file) {
        return Extras::default();
    }
    let hosts = kind != Kind::Yaml || scope::is_config_data(file);
    let kubernetes = kind == Kind::Yaml && text.lines().any(|line| line.starts_with("apiVersion:"));
    Extras {
        hosts,
        crons: hosts && !kubernetes,
    }
}

/// The variable name and value of a compose list item `NAME=value`, or the
/// whole value.
fn assigned(value: &str) -> &str {
    match value.split_once('=') {
        Some((name, rest))
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
        {
            rest
        }
        _ => value,
    }
}

/// True for five or six cron fields, one of them `*` or a step of it, alone or
/// as the default of `${NAME:-...}`.
fn is_cron(value: &str) -> bool {
    let value = assigned(value.trim()).trim_matches(['"', '\'']);
    let value = match value.strip_prefix("${").and_then(|v| v.strip_suffix('}')) {
        Some(inner) => inner
            .split_once(":-")
            .or_else(|| inner.split_once(':'))
            .map_or("", |(_, default)| default),
        None => value,
    };
    let fields: Vec<&str> = value.split_whitespace().collect();
    matches!(fields.len(), 5 | 6)
        && fields
            .iter()
            .any(|field| *field == "*" || field.starts_with("*/"))
        && fields.iter().all(|field| {
            field.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '*' | '?'))
                || ["MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN"]
                    .iter()
                    .any(|day| field.to_ascii_uppercase().starts_with(day))
        })
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '*' | '/' | ',' | '-' | '?' | ' ' | '#')
        })
}

fn extras(value: &str, wanted: Extras, seen: &mut Seen) {
    if wanted.hosts {
        seen.url(assigned(value).trim_matches(['"', '\'']));
    }
    if wanted.crons && is_cron(value) {
        seen.use_of(Hit::Sched(ScheduleKind::CronExpression));
    }
}

/// What a setting's name says: the product's own address, or a provider's
/// credential. A compose list item is `NAME=value`.
fn named(key: &str, value: &str, in_list: bool, wanted: Extras, seen: &mut Seen) {
    if !wanted.hosts {
        return;
    }
    let (key, value) = match value.split_once('=') {
        Some((name, rest)) if key.is_empty() => (name, rest),
        _ => (key, value),
    };
    seen.token(key);
    let itself = if in_list {
        hosts::names_only_itself(key)
    } else {
        hosts::names_itself(key)
    };
    if itself {
        seen.own_url(value.trim_matches(['"', '\'']));
    }
}

pub(super) fn read(kind: Kind, text: &str, wanted: Extras, seen: &mut Seen) {
    match kind {
        Kind::Crontab => {
            seen.line = 1;
            seen.use_of(Hit::Sched(ScheduleKind::Crontab));
        }
        Kind::Properties => lines(text, wanted, seen, true),
        Kind::Env => lines(text, wanted, seen, false),
        Kind::Yaml => {
            for entry in yaml::entries(text) {
                seen.line = entry.line;
                named(&entry.key, &entry.value, entry.in_list, wanted, seen);
                pair(&entry.path(), &entry.value, seen);
                extras(&entry.value, wanted, seen);
            }
        }
        Kind::Json => {
            // .NET reads its settings with comments.
            if let Ok(value) = serde_json::from_str::<Value>(&strip_jsonc(text)) {
                json(&value, "", false, 1, &QuotedLines::new(text), seen);
                json_urls(&value, wanted, seen);
            }
        }
        Kind::Xml => xml_config(text, wanted, seen),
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

/// The URL and cron values of `appsettings.json`.
fn json_urls(value: &Value, wanted: Extras, seen: &mut Seen) {
    match value {
        Value::Object(map) => map
            .values()
            .for_each(|child| json_urls(child, wanted, seen)),
        Value::Array(items) => items.iter().for_each(|item| json_urls(item, wanted, seen)),
        Value::String(text) => extras(text, wanted, seen),
        _ => {}
    }
}

/// The value of a line: what its quotes hold, or the text before a ` #`.
fn setting(raw: &str) -> &str {
    let raw = raw.trim();
    if let Some(quote) = raw.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        if let Some((value, _)) = raw[1..].split_once(quote) {
            return value;
        }
    }
    let comment = raw
        .match_indices('#')
        .find(|(at, _)| raw[..*at].ends_with([' ', '\t']));
    raw[..comment.map_or(raw.len(), |(at, _)| at)]
        .trim()
        .trim_matches(['"', '\''])
}

fn lines(text: &str, wanted: Extras, seen: &mut Seen, properties: bool) {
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
        let value = setting(&line[at + 1..]);
        let key = line[..at].trim();
        named(key, value, false, wanted, seen);
        pair(key, value, seen);
        extras(value, wanted, seen);
    }
}

/// JSON: every string leaf is a pair keyed by its path. Under a
/// `ConnectionStrings` object every string is a connection string.
fn json(
    value: &Value,
    path: &str,
    in_connection_strings: bool,
    line: u64,
    lines: &QuotedLines<'_>,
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
                let child_line = lines.of(key).unwrap_or(1);
                json(
                    child,
                    &child_path,
                    in_connection_strings || is_connection_strings_section(key),
                    child_line,
                    lines,
                    seen,
                );
            }
        }
        Value::Array(items) => {
            for item in items {
                json(item, path, in_connection_strings, line, lines, seen);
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
            let key = path.rsplit('.').next().unwrap_or(path);
            seen.line = lines.of(key).or_else(|| lines.of(text)).unwrap_or(1);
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

fn node_line(lines: &LineStarts, node: &Node<'_, '_>) -> u64 {
    lines.point(node.range().start).row as u64 + 1
}

fn xml_config(text: &str, wanted: Extras, seen: &mut Seen) {
    if !XML_MARKERS.iter().any(|marker| text.contains(marker)) {
        return;
    }
    let Some(doc) = xml::parse(text) else {
        return;
    };
    let root = doc.root_element();
    let namespace = root.tag_name().namespace().unwrap_or("");
    let lines = LineStarts::new(text.as_bytes());
    let root_line = node_line(&lines, &root);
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
        element(&lines, node, wanted, seen);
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

fn element(lines: &LineStarts, node: Node<'_, '_>, wanted: Extras, seen: &mut Seen) {
    seen.line = node_line(lines, &node);
    let tag = node.tag_name().name();
    if tag == "add" && parent_is(node, "connectionStrings") {
        connection_string(node, seen);
        return;
    }
    if tag == "add" && parent_is(node, "appSettings") {
        if let Some(key) = attribute(node, "key") {
            let value = attribute(node, "value").unwrap_or("");
            pair(key, value, seen);
            extras(value, wanted, seen);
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
fn connection_string(node: Node<'_, '_>, seen: &mut Seen) {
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
    use super::{read, Extras, Kind};
    use crate::extractors::touchpoints::names::Hit;
    use crate::extractors::touchpoints::Seen;
    use crate::report::{DatabaseKind, ScheduleKind};

    fn kinds(kind: Kind, text: &str) -> Seen {
        let mut seen = Seen::default();
        let wanted = Extras {
            hosts: true,
            crons: true,
        };
        read(kind, text, wanted, &mut seen);
        seen
    }

    #[test]
    fn cron_values_and_hosts_of_configuration_are_read() {
        let seen = kinds(
            Kind::Yaml,
            "services:\n  app:\n    environment:\n      SYNC: ${SYNC_CRON:-*/3 * * * *}\n      \
             API: https://api.acme.io/v1\n      - NIGHTLY=0 3 * * *\n      NOTE: '* a b c d'\n      RANGE: 1 2 3 4 5\n",
        );
        assert_eq!(
            seen.uses.get(&Hit::Sched(ScheduleKind::CronExpression)),
            Some(&2)
        );
        assert_eq!(seen.hosts.keys().collect::<Vec<_>>(), ["api.acme.io"]);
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
