//! Wrangler files (`wrangler.toml`, `.json`, `.jsonc`): the resources a Worker
//! is bound to and its cron triggers. A binding is counted by kind; its name,
//! id, bucket and pattern are read to tell two bindings apart, or to leave the
//! binding out of the environment variables, and dropped.

use crate::extractors::jsonc::strip_jsonc;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::report::{
    CloudKind, CloudflareBindingKind as B, DatabaseKind, ProviderKind, QueueKind, ScheduleKind,
    StorageKind,
};

use super::lines::QuotedLines;
use super::names::Hit;
use super::{hosts, Seen};

/// `name` is the last part of a lowercase file name.
pub(super) fn is_config(name: &str) -> bool {
    name.starts_with("wrangler.")
        && [".toml", ".json", ".jsonc"]
            .iter()
            .any(|extension| name.ends_with(extension))
}

fn parse(name: &str, text: &str) -> Option<Value> {
    let text = text.trim_start_matches('\u{feff}');
    if name.ends_with(".toml") {
        let table = text.parse::<toml::Table>().ok()?;
        return serde_json::to_value(table).ok();
    }
    serde_json::from_str(&strip_jsonc(text)).ok()
}

/// The list at a dotted path of a configuration scope.
fn list<'a>(scope: &'a Value, path: &str) -> &'a [Value] {
    path.split('.')
        .try_fold(scope, |value, key| value.get(key))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Binding lists: where they sit, their kind and the key that names one.
const LISTS: &[(&str, B, &str)] = &[
    ("d1_databases", B::D1Database, "binding"),
    ("kv_namespaces", B::KvNamespace, "binding"),
    ("r2_buckets", B::R2Bucket, "binding"),
    ("queues.producers", B::QueueProducer, "binding"),
    ("queues.consumers", B::QueueConsumer, "queue"),
    ("durable_objects.bindings", B::DurableObject, "name"),
    ("services", B::Service, "binding"),
    ("vectorize", B::Vectorize, "binding"),
    ("hyperdrive", B::Hyperdrive, "binding"),
    ("ratelimits", B::RateLimit, "name"),
    ("send_email", B::SendEmail, "name"),
    ("workflows", B::Workflow, "binding"),
    ("analytics_engine_datasets", B::AnalyticsEngine, "binding"),
];

const SINGLES: &[(&str, B)] = &[
    ("ai", B::WorkersAi),
    ("browser", B::BrowserRendering),
    ("images", B::Images),
];

#[derive(Default)]
pub(super) struct Bindings {
    pub counts: BTreeMap<B, u64>,
    /// Names the Worker's `env` holds that are not variables.
    pub names: BTreeSet<String>,
}

/// Every text in a value, at any depth. The parser bounds the depth.
pub(super) fn strings(value: &Value, visit: &mut impl FnMut(&str)) {
    match value {
        Value::String(text) => visit(text),
        Value::Array(items) => items.iter().for_each(|item| strings(item, visit)),
        Value::Object(map) => map.values().for_each(|item| strings(item, visit)),
        _ => {}
    }
}

/// Reads one Wrangler file. False when it does not parse.
pub(super) fn read(name: &str, text: &str, found: &mut Bindings, seen: &mut Seen) -> bool {
    seen.line = 1;
    seen.import_of(Hit::Cloud(CloudKind::Cloudflare));
    let Some(root) = parse(name, text) else {
        return false;
    };
    let lines = QuotedLines::new(text);
    let line_of = |value: &str| lines.of(value).unwrap_or(1);
    let environments = root
        .get("env")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|environments| environments.values());
    let mut bindings: BTreeSet<(B, String)> = BTreeSet::new();
    let mut crons: BTreeSet<String> = BTreeSet::new();
    for scope in std::iter::once(&root).chain(environments) {
        for (path, kind, key) in LISTS {
            for (index, item) in list(scope, path).iter().enumerate() {
                let name = item
                    .get(*key)
                    .and_then(Value::as_str)
                    .map_or_else(|| format!("#{index}"), str::to_string);
                bindings.insert((*kind, name));
            }
        }
        for (key, kind) in SINGLES {
            if let Some(item) = scope.get(*key).filter(|item| item.is_object()) {
                let name = item.get("binding").and_then(Value::as_str).unwrap_or("");
                bindings.insert((*kind, name.to_string()));
            }
        }
        for item in list(scope, "unsafe.bindings") {
            if item.get("type").and_then(Value::as_str) == Some("ratelimit") {
                let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                bindings.insert((B::RateLimit, name.to_string()));
            }
        }
        for migration in list(scope, "migrations") {
            for class in list(migration, "new_sqlite_classes") {
                if let Some(class) = class.as_str() {
                    bindings.insert((B::DurableObjectSqliteClass, class.to_string()));
                }
            }
        }
        crons.extend(
            list(scope, "triggers.crons")
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string),
        );
        for (name, value) in scope
            .get("vars")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            strings(value, &mut |value| {
                seen.line = line_of(value);
                if hosts::names_itself(name) {
                    seen.own_url(value);
                }
                seen.url(value);
            });
        }
        let routes = [scope.get("route"), scope.get("routes")];
        for route in routes.into_iter().flatten() {
            let all = route
                .as_array()
                .map_or(std::slice::from_ref(route), Vec::as_slice);
            for route in all {
                let pattern = route.get("pattern").unwrap_or(route);
                seen.own_url(pattern.as_str().unwrap_or(""));
            }
        }
    }
    for (kind, name) in bindings {
        *found.counts.entry(kind).or_default() += 1;
        seen.line = line_of(&name);
        let hit = match kind {
            B::D1Database => Some(Hit::Db(DatabaseKind::CloudflareD1)),
            B::DurableObjectSqliteClass => Some(Hit::Db(DatabaseKind::DurableObjectSqlite)),
            B::R2Bucket => Some(Hit::Storage(StorageKind::CloudflareR2)),
            B::KvNamespace => Some(Hit::Storage(StorageKind::CloudflareKv)),
            B::QueueProducer | B::QueueConsumer => Some(Hit::Queue(QueueKind::CloudflareQueues)),
            B::WorkersAi => Some(Hit::Provider(ProviderKind::CloudflareWorkersAi)),
            B::Vectorize => Some(Hit::Provider(ProviderKind::CloudflareVectorize)),
            _ => None,
        };
        if let Some(hit) = hit {
            seen.use_of(hit);
        }
        found.names.insert(name);
    }
    for cron in crons {
        seen.line = line_of(&cron);
        seen.use_of(Hit::Sched(ScheduleKind::CloudflareCron));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{read, Bindings, B};
    use crate::extractors::touchpoints::names::Hit;
    use crate::extractors::touchpoints::Seen;
    use crate::report::{DatabaseKind, QueueKind, ScheduleKind, StorageKind};

    fn parsed(name: &str, text: &str) -> (Bindings, Seen, bool) {
        let mut found = Bindings::default();
        let mut seen = Seen::default();
        let ok = read(name, text, &mut found, &mut seen);
        (found, seen, ok)
    }

    const JSONC: &str = r#"{
  // one worker, "d1_databases": []
  "name": "acme",
  /* block
     comment */
  "d1_databases": [{ "binding": "DB", "database_name": "x" },],
  "r2_buckets": [{ "binding": "FILES", "bucket_name": "y//z" }],
  "queues": { "producers": [{ "binding": "OUT", "queue": "q" }], "consumers": [{ "queue": "q" }] },
  "durable_objects": { "bindings": [{ "name": "ROOM", "class_name": "Room" }] },
  "migrations": [{ "tag": "v1", "new_sqlite_classes": ["Room"] }],
  "triggers": { "crons": ["*/5 * * * *", "0 3 * * *"] },
  "ai": { "binding": "AI" },
  "env": { "staging": { "d1_databases": [{ "binding": "DB" }], "triggers": { "crons": ["0 3 * * *"] } } },
}"#;

    #[test]
    fn jsonc_bindings_and_crons_are_counted_once_across_environments() {
        let (found, seen, ok) = parsed("wrangler.jsonc", JSONC);
        assert!(ok);
        for kind in [
            B::D1Database,
            B::R2Bucket,
            B::QueueProducer,
            B::QueueConsumer,
            B::DurableObject,
            B::DurableObjectSqliteClass,
            B::WorkersAi,
        ] {
            assert_eq!(found.counts.get(&kind), Some(&1), "{kind:?}");
        }
        assert_eq!(found.counts.len(), 7);
        let evidence = seen.evidence();
        assert_eq!(evidence[&Hit::Db(DatabaseKind::CloudflareD1)], 1);
        assert_eq!(evidence[&Hit::Db(DatabaseKind::DurableObjectSqlite)], 1);
        assert_eq!(evidence[&Hit::Storage(StorageKind::CloudflareR2)], 1);
        assert_eq!(evidence[&Hit::Queue(QueueKind::CloudflareQueues)], 2);
        assert_eq!(evidence[&Hit::Sched(ScheduleKind::CloudflareCron)], 2);
    }

    #[test]
    fn toml_bindings_are_read() {
        let (found, seen, ok) = parsed(
            "wrangler.toml",
            "name = \"acme\"\n[[kv_namespaces]]\nbinding = \"CACHE\"\nid = \"1\"\n\
             [triggers]\ncrons = [\"0 * * * *\"]\n[[ratelimits]]\nname = \"LIMIT\"\n",
        );
        assert!(ok);
        assert_eq!(found.counts[&B::KvNamespace], 1);
        assert_eq!(found.counts[&B::RateLimit], 1);
        assert_eq!(seen.evidence()[&Hit::Storage(StorageKind::CloudflareKv)], 1);
        assert!(found.names.contains("CACHE"));
    }

    #[test]
    fn a_file_with_no_binding_counts_none_and_a_broken_file_says_so() {
        let (found, seen, ok) = parsed("wrangler.json", r#"{"name":"acme","d1_databases":[]}"#);
        assert!(ok && found.counts.is_empty());
        assert_eq!(seen.evidence().len(), 1, "only the cloud family");
        assert!(!parsed("wrangler.jsonc", "{ \"d1_databases\": [").2);
    }
}
