//! What source code outside tests serves, reads and runs: routes, webhooks,
//! authentication, environment variables, external hosts, recurring timers,
//! and how storage and model clients are pointed at an endpoint.
//!
//! One walk over the tree `code` already parsed. A path, header or variable
//! name is compared with a table or counted, and dropped; only host names and
//! variable names travel to `finish`, which turns them into counts.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use tree_sitter::Node;

use crate::extract::FileInput;
use crate::extractors::component::RegionKind;
use crate::extractors::sql;
use crate::report::{
    AuthKind, DatabaseKind, DeviceCapability, HttpClientKind, ProviderKind, QueueKind,
    RouteFramework as R, ScheduleKind, StorageKind, WebScrapingKind,
};

use super::names::{driver_hit, Hit, Lang};
use super::{commands, hosts, markup, scope, Seen};

/// How the clients of one SDK are created: at the vendor's own endpoint, at
/// another one, or with options that cannot be read.
#[derive(Default)]
pub(super) struct Clients {
    pub own: u64,
    pub custom: BTreeSet<Option<StorageKind>>,
    pub unknown: u64,
}

impl Clients {
    pub fn add(&mut self, other: &Clients) {
        self.own += other.own;
        self.custom.extend(&other.custom);
        self.unknown += other.unknown;
    }
}

#[derive(Default)]
pub(super) struct Facts {
    pub routes: BTreeMap<R, u64>,
    pub webhooks: u64,
    pub signatures: u64,
    /// This file checks a signature and serves a request on a path that does
    /// not say webhook.
    pub signed_webhook: bool,
    pub middleware_paths: u64,
    /// Requests to a webhook address, and variables that hold one.
    pub outbound_webhooks: u64,
    /// The file turns session replay on, and the settings that unmask input.
    pub replay: bool,
    pub unmasked: u64,
    /// Tables that a string of the file creates.
    pub tables: BTreeSet<String>,
    pub s3: Clients,
    pub boto: Clients,
    pub openai: Clients,
    /// Lines of `setInterval` calls in a file that shows neither a server nor
    /// a user interface marker.
    pub pending_timers: Vec<u64>,
}

/// Where the code of a tree runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Server,
    /// On the server, to build the markup of a page.
    Markup,
    Browser,
    /// Neither the path nor the format says. The rest of the file can.
    Unknown,
}

impl Side {
    fn of(lang: Lang, file: &FileInput, region: Option<RegionKind>) -> Self {
        match region {
            Some(RegionKind::Frontmatter) => Self::Server,
            Some(RegionKind::Expression) => Self::Markup,
            Some(RegionKind::Script) => Self::Browser,
            None if lang == Lang::Js && scope::is_ui_path(file) => Self::Browser,
            None => Self::Unknown,
        }
    }
}

struct Walk<'a> {
    lang: Lang,
    /// The nodes from the root to the current one.
    path: Vec<Node<'a>>,
    source: &'a str,
    file: &'a FileInput,
    side: Side,
    imports: BTreeSet<String>,
    seen: &'a mut Seen,
    facts: &'a mut Facts,
    timers: Vec<(Side, u64)>,
    /// `process.env` or `document` and similar, seen anywhere in the file.
    server_marker: bool,
    ui_marker: bool,
    serves_http: bool,
    /// The file passes a request on to what stands behind it.
    hands_on: bool,
    whole_env: bool,
    schema_keys: BTreeSet<String>,
    exported_verbs: BTreeSet<String>,
    default_export: bool,
    event_handler: bool,
    outbound_interface: bool,
    /// A Swift file that names the environment of its process.
    reads_process_environment: bool,
    /// Settings that hold the address of a webhook, read from any object.
    receivers: BTreeSet<String>,
    /// Settings that unmask input, whether or not a recording is on.
    unmasked: u64,
    /// Paths compared by hand, and whether one comparison accepts a POST.
    compared: BTreeMap<String, bool>,
}

/// Reads the trees of one file as one: a path, a marker or an import belongs
/// to the file, however many scripts it has. The trees of a component come
/// with their region; a source file is one tree without.
pub(super) fn read<'a>(
    lang: Lang,
    trees: &[(Node<'a>, Option<RegionKind>)],
    source: &'a str,
    file: &'a FileInput,
    imports: &[(String, u64)],
    seen: &'a mut Seen,
    facts: &'a mut Facts,
) {
    let imports = imports
        .iter()
        .map(|(name, _)| {
            let lower = name.to_ascii_lowercase();
            lower.strip_prefix("node:").unwrap_or(&lower).to_string()
        })
        .collect();
    let mut walk = Walk {
        lang,
        source,
        file,
        side: Side::Unknown,
        imports,
        seen,
        facts,
        path: Vec::new(),
        timers: Vec::new(),
        server_marker: false,
        ui_marker: false,
        serves_http: false,
        hands_on: false,
        whole_env: false,
        schema_keys: BTreeSet::new(),
        exported_verbs: BTreeSet::new(),
        default_export: false,
        event_handler: false,
        outbound_interface: false,
        reads_process_environment: lang == Lang::Swift
            && file
                .text()
                .is_some_and(|text| text.contains("processInfo.environment")),
        receivers: BTreeSet::new(),
        unmasked: 0,
        compared: BTreeMap::new(),
    };
    for (root, region) in trees {
        walk.side = Side::of(lang, file, *region);
        let served = walk.serves_http;
        walk.run(*root);
        if walk.side == Side::Browser {
            // A `Response` made in a page answers no request to the server.
            walk.serves_http = served;
        }
    }
    walk.finish(trees.iter().any(|(_, region)| region.is_some()));
}

const STRING_KINDS: &[&str] = &[
    "string",
    "template_string",
    "string_literal",
    "raw_string_literal",
    "verbatim_string_literal",
    "interpolated_string_expression",
    "encapsed_string",
    "multiline_string_literal",
    "line_string_literal",
    "multi_line_string_literal",
];

const CALL_KINDS: &[&str] = &[
    "call_expression",
    "call",
    "method_invocation",
    "invocation_expression",
    "function_call_expression",
    "member_call_expression",
    "scoped_call_expression",
    "new_expression",
    "object_creation_expression",
];

const VERBS: &[&str] = &[
    "get", "post", "put", "patch", "delete", "head", "options", "all",
];

const NODE_BUILTINS: &[&str] = &[
    "fs",
    "fs/promises",
    "path",
    "http",
    "https",
    "http2",
    "net",
    "child_process",
    "os",
    "crypto",
    "worker_threads",
    "cluster",
];

const SERVER_LIBRARIES: &[&str] = &[
    "express",
    "fastify",
    "hono",
    "koa",
    "@nestjs/common",
    "discord.js",
    "bullmq",
    "pg",
    "ws",
];

const UI_LIBRARIES: &[&str] = &[
    "react",
    "react-dom",
    "vue",
    "svelte",
    "preact",
    "solid-js",
    "@angular/core",
    "three",
    "jquery",
];

/// Headers that carry a webhook signature, lowercase.
const SIGNATURE_HEADERS: &[&str] = &[
    "stripe-signature",
    "x-hub-signature",
    "x-hub-signature-256",
    "x-line-signature",
    "x-slack-signature",
    "x-signature-ed25519",
    "x-twilio-signature",
    "x-shopify-hmac-sha256",
    "x-gitlab-token",
    "svix-signature",
    "webhook-signature",
    "x-square-hmacsha256-signature",
    "x-payjp-webhook-token",
    "paypal-transmission-sig",
    "paddle-signature",
    "x-zm-signature",
    "x-webhook-signature",
    "x-cal-signature-256",
];

/// The provider that sends a signature header, where only one does.
const SIGNED_BY: &[(&str, ProviderKind)] = &[
    ("stripe-signature", ProviderKind::Stripe),
    ("x-line-signature", ProviderKind::Line),
    ("x-slack-signature", ProviderKind::Slack),
    ("x-signature-ed25519", ProviderKind::Discord),
    ("x-twilio-signature", ProviderKind::Twilio),
    ("x-shopify-hmac-sha256", ProviderKind::Shopify),
    ("x-gitlab-token", ProviderKind::Gitlab),
    ("x-square-hmacsha256-signature", ProviderKind::Square),
    ("x-payjp-webhook-token", ProviderKind::Payjp),
    ("paypal-transmission-sig", ProviderKind::Paypal),
    ("paddle-signature", ProviderKind::Paddle),
    ("x-cal-signature-256", ProviderKind::CalCom),
];

/// Functions of vendor SDKs that verify a webhook signature.
const VERIFY_FUNCTIONS: &[&str] = &[
    "constructEvent",
    "constructEventAsync",
    "construct_event",
    "ConstructEvent",
    "validateSignature",
    "verifyKeyMiddleware",
    "verifySlackRequest",
    "validateRequest",
    "validateExpressRequest",
];

/// Usual names of what routes are declared on.
const ROUTERS: &[&str] = &["app", "router", "server", "fastify", "api", "Route"];

/// Functions that send a request to the address they are given first.
const SENDERS: &[&str] = &[
    "fetch",
    "$fetch",
    "ofetch",
    "post",
    "Post",
    "PostAsync",
    "PostAsJsonAsync",
    "postForEntity",
    "postForObject",
    "request",
    "urlopen",
    "Request",
    "curl_init",
    "WebhookClient",
    "IncomingWebhook",
];

/// Functions that show their text to a person.
const PRINTERS: &[&str] = &[
    "debug",
    "echo",
    "error",
    "fatal",
    "info",
    "log",
    "print",
    "printf",
    "println",
    "puts",
    "trace",
    "warn",
    "warning",
    "writeln",
    "WriteLine",
];

/// Functions that start a program. `run` and `call` count for `subprocess` only.
const STARTERS: &[&str] = &[
    "exec",
    "execSync",
    "execAsync",
    "execFile",
    "execFileSync",
    "execa",
    "execaSync",
    "spawn",
    "spawnSync",
    "check_output",
    "check_call",
    "Popen",
    "create_subprocess_exec",
    "create_subprocess_shell",
    "system",
    "popen",
    "shell_exec",
    "passthru",
    "proc_open",
    "ProcessBuilder",
];

const GUARD_FUNCTIONS: &[&str] = &[
    "bearerAuth",
    "basicAuth",
    "requireAuth",
    "withAuth",
    "clerkMiddleware",
    "authMiddleware",
    "requireUserSession",
    "getServerSession",
];

/// A literal without its prefix letters and quotes.
fn literal(raw: &str) -> &str {
    let Some(at) = raw.find(['"', '\'', '`']) else {
        return raw;
    };
    if at > 4 {
        return raw;
    }
    raw[at..]
        .trim_end_matches('#')
        .trim_matches(['"', '\'', '`'])
}

fn upper_snake(name: &str) -> bool {
    name.len() >= 3
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// A path word `webhook` or `webhooks` that starts or is a segment, or ends
/// one as in `/stripe-webhook`.
pub(super) fn names_webhook(path: &str) -> bool {
    path.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("webhook") || word.eq_ignore_ascii_case("webhooks"))
}

impl<'a> Walk<'a> {
    fn text(&self, node: Node<'a>) -> &'a str {
        self.source.get(node.byte_range()).unwrap_or("")
    }

    /// The value of a string, with `${}` for each expression in it. A string in
    /// such an expression is read by itself, so nested ones are not read twice.
    fn string_value(&self, node: Node<'a>) -> Cow<'a, str> {
        let mut own = String::new();
        let mut from = node.start_byte();
        let mut cursor = node.walk();
        for part in node.named_children(&mut cursor) {
            let is_expression = matches!(
                part.kind(),
                "template_substitution" | "interpolation" | "interpolated_expression"
            );
            if is_expression {
                own.push_str(self.source.get(from..part.start_byte()).unwrap_or(""));
                own.push_str("${}");
                from = part.end_byte();
            }
        }
        if own.is_empty() {
            return Cow::Borrowed(literal(self.text(node)));
        }
        own.push_str(self.source.get(from..node.end_byte()).unwrap_or(""));
        Cow::Owned(literal(&own).to_string())
    }

    /// The parent of a node on the current path. `Node::parent` walks down from
    /// the root, which is quadratic in a deeply nested file.
    fn up(&self, node: Node<'a>) -> Option<Node<'a>> {
        let at = self.path.iter().rposition(|on| on.id() == node.id())?;
        self.path.get(at.checked_sub(1)?).copied()
    }

    fn compact(&self, node: Node<'a>) -> String {
        if node.byte_range().len() > 400 {
            return String::new();
        }
        self.text(node)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect()
    }

    fn at(&mut self, node: Node<'a>) {
        self.seen.line = node.start_position().row as u64 + 1;
    }

    fn hit(&mut self, node: Node<'a>, hit: Hit) {
        self.at(node);
        self.seen.use_of(hit);
    }

    fn imports_any(&self, names: &[&str]) -> bool {
        names.iter().any(|name| {
            self.imports.contains(*name)
                || ['.', '/', ':'].iter().any(|end| {
                    // The set is sorted, so what starts with this is next.
                    let part = format!("{name}{end}");
                    let mut from = self.imports.range(part.clone()..);
                    from.next().is_some_and(|import| import.starts_with(&part))
                })
        })
    }

    fn route(&mut self, framework: R, path: Option<&str>, posts: bool) {
        *self.facts.routes.entry(framework).or_default() += 1;
        if posts && path.is_some_and(names_webhook) {
            self.facts.webhooks += 1;
        }
    }

    fn run(&mut self, root: Node<'a>) {
        let mut stack = vec![(root, 0)];
        while let Some((node, depth)) = stack.pop() {
            self.path.truncate(depth);
            self.path.push(node);
            let kind = node.kind();
            if matches!(kind, "comment" | "line_comment" | "block_comment") {
                continue;
            }
            if matches!(kind, "assignment" | "assignment_expression") {
                self.assignment(node);
            }
            if STRING_KINDS.contains(&kind) {
                self.string(node);
            } else if CALL_KINDS.contains(&kind) {
                self.call(node);
            } else {
                match self.lang {
                    Lang::Js => self.js(node),
                    Lang::Python => self.python(node),
                    Lang::Java | Lang::Kotlin => self.jvm(node),
                    Lang::Csharp => self.csharp(node),
                    Lang::Php | Lang::Dart | Lang::Swift | Lang::Rust => self.index_env(node),
                }
            }
            let mut cursor = node.walk();
            let mut children: Vec<Node<'a>> = node.children(&mut cursor).collect();
            if self.lang == Lang::Rust {
                self.drop_rust_tests(&mut children);
            }
            stack.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
        }
    }

    /// Takes out the items under `#[cfg(test)]` or `#[test]`. Read in order:
    /// `prev_named_sibling` counts from the first child, which is quadratic in
    /// a file of comments.
    fn drop_rust_tests(&self, siblings: &mut Vec<Node<'a>>) {
        let mut test = false;
        siblings.retain(|item| {
            match item.kind() {
                "attribute_item" => {
                    let text = self.compact(*item);
                    test |= text.contains("cfg(test)") || text == "#[test]";
                }
                "mod_item" | "function_item" => return !std::mem::take(&mut test),
                "line_comment" | "block_comment" => {}
                _ if item.is_named() => test = false,
                _ => {}
            }
            true
        });
    }

    // Strings.

    fn string(&mut self, node: Node<'a>) {
        let parent = self.up(node).map_or("", |p| p.kind());
        if self.lang == Lang::Python && parent == "expression_statement" {
            return;
        }
        let value = &*self.string_value(node);
        let tables = sql::created(value, sql::Place::Code);
        if !tables.is_empty() && !self.is_message(node) {
            self.facts.tables.extend(tables);
        }
        if value.len() > 20_000 || value.is_empty() {
            return;
        }
        self.at(node);
        if value.contains("://") && !self.is_link(node) {
            if self.names_itself(node) {
                self.seen.own_url(value);
            }
            self.seen.url(value);
        }
        if value.len() <= 200 && value.ends_with(".json") {
            self.seen.json_refs.insert(value.to_string());
        }
        if value.len() > 40 && is_queue_query(value) {
            self.seen.use_of(Hit::Queue(QueueKind::DatabaseQueue));
        }
        if value.len() <= 40 {
            let lower = value.to_ascii_lowercase();
            if SIGNATURE_HEADERS.contains(&lower.as_str()) && self.is_read(node) {
                self.facts.signatures += 1;
                if let Some((_, sender)) = SIGNED_BY.iter().find(|(header, _)| *header == lower) {
                    self.seen.use_of(Hit::Provider(*sender));
                }
            } else if lower == "cf-access-jwt-assertion" && self.is_read(node) {
                self.seen
                    .use_of(Hit::Provider(ProviderKind::CloudflareAccess));
            } else if lower == "authorization" && self.is_server_code() && self.is_read(node) {
                self.seen.use_of(Hit::Auth(AuthKind::AuthorizationHeader));
            }
        }
    }

    /// A text for a reader: an argument of a call that prints, or of an error.
    fn is_message(&self, node: Node<'a>) -> bool {
        let mut up = self.up(node);
        for _ in 0..4 {
            let Some(list) = up else {
                return false;
            };
            up = self.up(list);
            if matches!(
                list.kind(),
                "arguments" | "argument_list" | "value_arguments"
            ) {
                return up.is_some_and(|call| {
                    let callee = self.callee(call, list);
                    let last = last_segment(&callee);
                    PRINTERS.contains(&last)
                        || last.ends_with("Error")
                        || last.ends_with("Exception")
                });
            }
        }
        false
    }

    fn is_server_code(&self) -> bool {
        self.side != Side::Browser
    }

    /// A string that is only a link target: a JSX `href`.
    fn is_link(&self, node: Node<'a>) -> bool {
        let mut up = self.up(node);
        for _ in 0..2 {
            let Some(parent) = up else {
                return false;
            };
            if parent.kind() == "jsx_attribute" {
                let href = parent
                    .named_child(0)
                    .is_some_and(|name| self.text(name) == "href");
                return href && !self.up(parent).is_some_and(|tag| self.is_loading_link(tag));
            }
            up = self.up(parent);
        }
        false
    }

    /// `<link rel="stylesheet" ...>` and the like, whose `href` a page loads.
    fn is_loading_link(&self, tag: Node<'a>) -> bool {
        let is_link = tag
            .child_by_field_name("name")
            .is_some_and(|name| self.text(name) == "link");
        is_link
            && markup::LOADING_RELS
                .iter()
                .any(|rel| self.compact(tag).contains(rel))
    }

    /// A string that a setting for the product's own address holds: a variable
    /// of such a name, or a property of one in a file of settings. A property
    /// elsewhere can be the address of anybody. In a config file `site` is one
    /// too.
    fn names_itself(&self, node: Node<'a>) -> bool {
        let mut up = self.up(node);
        for _ in 0..4 {
            let Some(parent) = up else {
                return false;
            };
            let name = parent
                .child_by_field_name("name")
                .or_else(|| parent.child_by_field_name("key"))
                .or_else(|| parent.child_by_field_name("left"));
            if let Some(name) = name.filter(|name| name.byte_range().len() <= 60) {
                let name = literal(self.text(name));
                let property = matches!(
                    parent.kind(),
                    "pair" | "keyword_argument" | "named_argument" | "argument"
                );
                if property && !hosts::names_only_itself(name) {
                    let listed = self.path.iter().rev().take(12);
                    let listed = listed
                        .map(Node::kind)
                        .any(|kind| matches!(kind, "array" | "list"));
                    return !listed
                        && scope::holds_settings(self.file)
                        && (hosts::names_itself(name)
                            || (name == "site" && self.file.file_stem().ends_with(".config")));
                }
                return hosts::names_itself(name);
            }
            up = self.up(parent);
        }
        false
    }

    /// True for the name a header or key is read by: the last argument of a
    /// reading call (`headers.get('x')`), or an index that is not assigned to.
    fn is_read(&self, node: Node<'a>) -> bool {
        let mut child = node;
        let Some(mut parent) = self.up(node) else {
            return false;
        };
        if matches!(
            parent.kind(),
            "argument" | "value_argument" | "keyword_argument"
        ) {
            child = parent;
            parent = match self.up(parent) {
                Some(up) => up,
                None => return false,
            };
        }
        match parent.kind() {
            "arguments" | "argument_list" | "value_arguments" => {
                if parent
                    .named_child(parent.named_child_count().saturating_sub(1) as u32)
                    .map(|last| last.id())
                    != Some(child.id())
                {
                    return false;
                }
                let Some(call) = self.up(parent) else {
                    return false;
                };
                let callee = self.callee(call, parent);
                let last = last_segment(&callee);
                matches!(
                    last,
                    "get"
                        | "getHeader"
                        | "getRequestHeader"
                        | "header"
                        | "has"
                        | "getFirst"
                        | "Header"
                        | "GetValue"
                        | "TryGetValue"
                )
            }
            "subscript_expression"
            | "subscript"
            | "element_access_expression"
            | "bracketed_argument_list"
            | "index_expression" => {
                let index = if parent.kind() == "bracketed_argument_list" {
                    match self.up(parent) {
                        Some(up) => up,
                        None => return false,
                    }
                } else {
                    parent
                };
                let assigned = self.up(index).is_some_and(|up| {
                    matches!(
                        up.kind(),
                        "assignment_expression" | "assignment" | "augmented_assignment_expression"
                    ) && up.child_by_field_name("left").map(|left| left.id()) == Some(index.id())
                });
                !assigned
            }
            _ => false,
        }
    }

    // Calls.

    /// The called name with its receiver, without spaces or type arguments:
    /// the text before the argument list.
    fn callee(&self, call: Node<'a>, arguments: Node<'a>) -> String {
        let end = arguments.start_byte().max(call.start_byte());
        // A chain of calls nests, so only the end of a long one is read.
        let start = call.start_byte().max(end.saturating_sub(800));
        let raw = String::from_utf8_lossy(&self.source.as_bytes()[start..end]);
        let tail_start = raw
            .char_indices()
            .rev()
            .nth(199)
            .map_or(0, |(index, _)| index);
        let mut name: String = raw[tail_start..]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if matches!(call.kind(), "new_expression" | "object_creation_expression") {
            name = name.strip_prefix("new").unwrap_or(&name).to_string();
        }
        if name.ends_with('>') {
            if let Some(at) = name.find('<') {
                name.truncate(at);
            }
        }
        name.trim_end_matches("?.").to_string()
    }

    fn arguments<'t>(&self, call: Node<'t>) -> Option<Node<'t>> {
        let lists = ["value_arguments", "arguments", "argument_list"];
        let child = |node: Node<'t>, kinds: &[&str]| {
            let mut cursor = node.walk();
            let found = node
                .children(&mut cursor)
                .find(|child| kinds.contains(&child.kind()));
            found
        };
        call.child_by_field_name("arguments")
            .or_else(|| child(call, &lists))
            // Swift puts the list, and a closure after it, in a suffix.
            .or_else(|| child(child(call, &["call_suffix"])?, &lists))
    }

    fn argument_nodes<'t>(&self, arguments: Node<'t>) -> Vec<Node<'t>> {
        let mut cursor = arguments.walk();
        arguments
            .named_children(&mut cursor)
            .filter(|child| !child.kind().contains("comment"))
            .map(|child| {
                if matches!(child.kind(), "argument" | "value_argument") {
                    child
                        .child_by_field_name("value")
                        .or_else(|| child.named_child(0))
                        .unwrap_or(child)
                } else {
                    child
                }
            })
            .collect()
    }

    fn first_string(&self, arguments: &[Node<'a>]) -> Option<&'a str> {
        let first = arguments.first()?;
        STRING_KINDS
            .contains(&first.kind())
            .then(|| literal(self.text(*first)))
    }

    fn call(&mut self, node: Node<'a>) {
        let Some(list) = self.arguments(node) else {
            return;
        };
        let callee = self.callee(node, list);
        if callee.is_empty() {
            return;
        }
        let args = self.argument_nodes(list);
        let first = self.first_string(&args);
        let last = last_segment(&callee).to_string();
        if VERIFY_FUNCTIONS.contains(&last.as_str()) && !args.is_empty() {
            self.facts.signatures += 1;
        }
        if GUARD_FUNCTIONS.contains(&last.as_str()) || callee == "passport.authenticate" {
            self.hit(node, Hit::Auth(AuthKind::RouteGuard));
        }
        self.program(node, &callee, &last, &args, first);
        self.sends_to_webhook(&callee, &last, &args);
        match self.lang {
            Lang::Js => self.js_call(node, &callee, &last, &args, first),
            Lang::Python => self.python_call(node, &callee, &last, &args, first),
            Lang::Java | Lang::Kotlin => match last.as_str() {
                "getenv" if callee.ends_with("System.getenv") => self.env(first),
                "scheduleAtFixedRate" | "scheduleWithFixedDelay" => {
                    self.hit(node, Hit::Sched(ScheduleKind::RecurringTimer));
                }
                "endpointOverride" | "withEndpointConfiguration" => self.custom_endpoint(list),
                _ => {}
            },
            Lang::Csharp => match last.as_str() {
                "GetEnvironmentVariable" => self.env(first),
                "PeriodicTimer" => self.hit(node, Hit::Sched(ScheduleKind::RecurringTimer)),
                "UseAuthentication" | "AddAuthentication" => {
                    self.hit(node, Hit::Auth(AuthKind::Framework));
                }
                "MapGet" | "MapPost" | "MapPut" | "MapDelete" | "MapPatch" | "MapMethods"
                    if first.is_some() =>
                {
                    let accepts = matches!(last.as_str(), "MapPost" | "MapMethods");
                    self.route(R::AspNet, first, accepts);
                }
                _ => {}
            },
            Lang::Php => self.php_call(node, &callee, &last, &args, first),
            Lang::Rust => match last.as_str() {
                "var" | "var_os"
                    if callee.ends_with("env::var") || callee.ends_with("env::var_os") =>
                {
                    self.env(first);
                }
                "interval" if callee.ends_with("time::interval") => {
                    self.hit(node, Hit::Sched(ScheduleKind::RecurringTimer));
                }
                "endpoint_url" => self.custom_endpoint(list),
                "route"
                    if first.is_some_and(|p| p.starts_with('/')) && self.imports_any(&["axum"]) =>
                {
                    let posts = args.get(1).is_some_and(|handler| {
                        let text = self.text(*handler);
                        text.contains("post(") || text.contains("any(")
                    });
                    self.route(R::Axum, first, posts);
                }
                _ => {}
            },
            Lang::Dart => {
                if last == "fromEnvironment" {
                    self.env(first);
                }
            }
            Lang::Swift => {
                let of_process = callee.ends_with("ProcessInfo.processInfo.environment")
                    || (last == "environment" && self.reads_process_environment);
                if callee == "getenv" || of_process {
                    self.env(first);
                }
                if matches!(
                    callee.as_str(),
                    "CGRequestScreenCaptureAccess" | "CGPreflightScreenCaptureAccess"
                ) {
                    self.hit(node, Hit::Device(DeviceCapability::ScreenCapture));
                }
            }
        }
    }

    /// `fetch(config.webhookUrl)`: a request to an address with that name.
    fn sends_to_webhook(&mut self, callee: &str, last: &str, args: &[Node<'a>]) {
        // `app.post(path, handler)` receives.
        let router = callee.split('.').next().unwrap_or("");
        if ROUTERS.contains(&router) {
            return;
        }
        let requests = SENDERS.contains(&last);
        let sends = requests
            || words_of(last).first().is_some_and(|word| {
                matches!(word.as_str(), "SEND" | "POST" | "NOTIFY" | "DELIVER")
            });
        let Some(address) = args.first().filter(|_| sends) else {
            return;
        };
        let text = self.compact(*address);
        let named = if STRING_KINDS.contains(&address.kind()) {
            // Only what is filled in: a literal address is a host of its own.
            text.split(['{', '$', '\\'])
                .skip(1)
                .filter_map(|part| part.split(['}', '/', '?']).next())
                .any(|part| names_webhook_address(part, requests))
        } else {
            !matches!(address.kind(), "object" | "dictionary")
                && names_webhook_address(&text, requests)
        };
        self.facts.outbound_webhooks += u64::from(named);
    }

    /// A provider's command line tool that the code starts: `spawn('gh', args)`,
    /// `run(['gh', 'pr'])`, `exec('gh pr create')`.
    fn program(
        &mut self,
        node: Node<'a>,
        callee: &str,
        last: &str,
        args: &[Node<'a>],
        first: Option<&'a str>,
    ) {
        let starts = match last {
            "run" | "call" => callee.contains("subprocess"),
            "new" => callee.ends_with("Command::new"),
            _ => STARTERS.contains(&last),
        };
        if !starts {
            return;
        }
        let list = args
            .first()
            .filter(|arg| matches!(arg.kind(), "array" | "list" | "array_creation_expression"))
            .and_then(|list| list.named_child(0))
            .map(|item| literal(self.text(item)));
        let found: Vec<ProviderKind> = match (first, list) {
            (Some(line), _) if line.contains(' ') => commands::in_line(line).collect(),
            (Some(program), _) | (None, Some(program)) => {
                commands::named(program).into_iter().collect()
            }
            _ => Vec::new(),
        };
        for provider in found {
            self.hit(node, Hit::Provider(provider));
        }
    }

    fn env(&mut self, name: Option<&str>) {
        let Some(name) = name else {
            return;
        };
        let valid = !name.is_empty()
            && name.len() <= 100
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if valid {
            self.seen.env.insert(name.to_string());
        }
    }

    fn js_call(
        &mut self,
        node: Node<'a>,
        callee: &str,
        last: &str,
        args: &[Node<'a>],
        first: Option<&str>,
    ) {
        if matches!(callee, "createServer") || last == "createServer" || last == "writeHead" {
            self.serves_http = true;
        }
        if node.kind() == "new_expression" {
            match callee {
                "Response" | "NextResponse" => self.serves_http = true,
                "S3Client" | "S3" => {
                    if self.imports_any(&["@aws-sdk/client-s3"]) {
                        let endpoint =
                            self.endpoint(args.first().copied(), "endpoint", "amazonaws.com");
                        record(&mut self.facts.s3, endpoint);
                    }
                }
                "OpenAI" => {
                    let endpoint = self.endpoint(args.first().copied(), "baseURL", "openai.com");
                    record(&mut self.facts.openai, endpoint);
                }
                "ProxyConfiguration" => {
                    self.hit(node, Hit::Scrape(WebScrapingKind::ProxyConfiguration));
                }
                _ => {}
            }
            return;
        }
        if last.ends_with("EventHandler") && !callee.contains('.') {
            self.event_handler = true;
        }
        match callee {
            "next" | "NextResponse.next" | "context.next" | "ctx.next" => self.hands_on = true,
            "setInterval" | "globalThis.setInterval" => {
                let line = node.start_position().row as u64 + 1;
                self.timers.push((self.side, line));
            }
            "createOpenAI" => {
                let endpoint = self.endpoint(args.first().copied(), "baseURL", "openai.com");
                record(&mut self.facts.openai, endpoint);
            }
            "Deno.env.get" => {
                self.server_marker = true;
                self.env(first);
            }
            "Response.json" => self.serves_http = true,
            "https.request" | "https.get" | "http.request" | "http.get" | "http2.connect"
                if self.imports_any(&["http", "https", "http2"]) =>
            {
                self.hit(node, Hit::Http(HttpClientKind::NodeHttp));
            }
            _ => {}
        }
        if callee.ends_with("navigator.bluetooth.requestDevice") {
            self.hit(node, Hit::Device(DeviceCapability::Bluetooth));
        } else if callee.contains("navigator.geolocation.") {
            self.hit(node, Hit::Device(DeviceCapability::Location));
        } else if callee == "Notification.requestPermission"
            || callee.ends_with("pushManager.subscribe")
        {
            self.hit(node, Hit::Device(DeviceCapability::Notifications));
        } else if last == "getDisplayMedia" || callee == "desktopCapturer.getSources" {
            self.hit(node, Hit::Device(DeviceCapability::ScreenCapture));
        } else if last == "getUserMedia" {
            let options = args.first().map_or("", |arg| self.text(*arg));
            if options.contains("audio") {
                self.hit(node, Hit::Device(DeviceCapability::Microphone));
            }
            if options.contains("video") {
                self.hit(node, Hit::Device(DeviceCapability::Camera));
            }
        }
        match last {
            "createProxyConfiguration" => {
                self.hit(node, Hit::Scrape(WebScrapingKind::ProxyConfiguration));
            }
            "upsertJobScheduler" => self.hit(node, Hit::Sched(ScheduleKind::JsScheduler)),
            "skipLocked" => self.hit(node, Hit::Queue(QueueKind::DatabaseQueue)),
            "setAlarm" if callee.ends_with("storage.setAlarm") => {
                self.hit(node, Hit::Sched(ScheduleKind::DurableObjectAlarm));
            }
            "replayIntegration" | "startSessionReplayRecording" | "startSessionRecording" => {
                self.facts.replay = true;
            }
            "init" if matches!(callee, "LogRocket.init" | "FullStory.init" | "Clarity.init") => {
                self.facts.replay = true;
            }
            "record" if self.imports_any(&["rrweb"]) => self.facts.replay = true,
            _ => {}
        }
        self.js_route(callee, last, args, first);
        self.js_path_test(node, callee, last, first);
    }

    fn js_framework(&self) -> Option<R> {
        [
            (&["express"][..], R::Express),
            (&["fastify"][..], R::Fastify),
            (&["hono", "@hono/zod-openapi"][..], R::Hono),
            (&["koa-router", "@koa/router"][..], R::Koa),
        ]
        .into_iter()
        .find(|(names, _)| self.imports_any(names))
        .map(|(_, framework)| framework)
    }

    fn js_route(&mut self, callee: &str, last: &str, args: &[Node<'a>], first: Option<&str>) {
        if !callee.contains('.') {
            return;
        }
        let Some(framework) = self.js_framework() else {
            return;
        };
        if VERBS.contains(&last) || last == "del" {
            if args.len() >= 2 && first.is_some_and(|path| path.starts_with(['/', '*'])) {
                self.route(framework, first, matches!(last, "post" | "all"));
            }
            return;
        }
        if last != "route" {
            return;
        }
        if framework == R::Fastify {
            let options = args.first().filter(|arg| arg.kind() == "object").copied();
            if let Some(url) = options.and_then(|object| self.property(object, "url")) {
                let path = literal(self.text(url));
                self.route(framework, Some(path), true);
            }
        } else if framework == R::Express
            && args.len() == 1
            && first.is_some_and(|path| path.starts_with('/'))
        {
            self.route(framework, first, true);
        }
    }

    /// The value of a property of an object literal.
    fn property<'t>(&self, object: Node<'t>, name: &str) -> Option<Node<'t>> {
        let mut cursor = object.walk();
        let found = object.named_children(&mut cursor).find(|pair| {
            pair.kind() == "pair"
                && pair
                    .child_by_field_name("key")
                    .is_some_and(|key| literal(self.text(key)) == name)
        });
        found.and_then(|pair| pair.child_by_field_name("value"))
    }

    /// Where a client's options point it.
    fn endpoint(&self, options: Option<Node<'a>>, key: &str, own_domain: &str) -> Endpoint {
        let Some(options) = options else {
            return Endpoint::Own;
        };
        if options.kind() != "object" {
            return Endpoint::Unknown;
        }
        if let Some(value) = self.property(options, key) {
            return self.endpoint_value(value, own_domain);
        }
        let mut cursor = options.walk();
        let hidden = options.named_children(&mut cursor).any(|child| {
            child.kind() == "spread_element"
                || (child.kind() == "shorthand_property_identifier" && self.text(child) == key)
        });
        if hidden {
            Endpoint::Unknown
        } else {
            Endpoint::Own
        }
    }

    fn endpoint_value(&self, value: Node<'a>, own_domain: &str) -> Endpoint {
        let raw = self.text(value);
        if STRING_KINDS.contains(&value.kind()) {
            return match hosts::external(literal(raw)) {
                Some(found) if found.host.ends_with(own_domain) => Endpoint::Own,
                Some(found) => Endpoint::Custom(found.hits.iter().find_map(|hit| match hit {
                    Hit::Storage(kind) => Some(*kind),
                    _ => None,
                })),
                None => Endpoint::Unknown,
            };
        }
        let optional = ["undefined", "?", "||", "??", "None", " if "]
            .iter()
            .any(|marker| raw.contains(marker));
        if optional || value.kind() == "undefined" {
            return Endpoint::Unknown;
        }
        // A name or an environment read: another host in this file tells which.
        Endpoint::Variable
    }

    fn custom_endpoint(&mut self, arguments: Node<'a>) {
        let text = self.text(arguments);
        if text.contains("localhost") || text.contains("127.0.0.1") {
            self.facts.s3.unknown += 1;
        } else {
            record(&mut self.facts.s3, Endpoint::Variable);
        }
    }

    /// `pathname.startsWith('/x')` and `pathname.match(/^\/x/)`.
    fn js_path_test(&mut self, node: Node<'a>, callee: &str, last: &str, first: Option<&str>) {
        let Some(object) = callee.strip_suffix(last).map(|o| o.trim_end_matches('.')) else {
            return;
        };
        if !matches!(last, "startsWith" | "match") || !is_request_path(object) {
            return;
        }
        let path = match first {
            Some(path) => path.to_string(),
            None => self
                .arguments(node)
                .and_then(|list| list.named_child(0))
                .filter(|arg| arg.kind() == "regex")
                .map(|arg| self.text(arg).to_string())
                .unwrap_or_default(),
        };
        self.compare(node, &path);
    }

    /// Records one hand-compared path. A comparison joined with a method test
    /// for another method does not accept a POST. In a page, and in the markup
    /// of one, a comparison picks what to show and serves nothing.
    fn compare(&mut self, node: Node<'a>, path: &str) {
        // `//` starts an address of another site, not a path.
        if !path.starts_with('/')
            || path.starts_with("//")
            || matches!(self.side, Side::Browser | Side::Markup)
        {
            return;
        }
        let mut around = node;
        while let Some(up) = self.up(around) {
            let joins = matches!(up.kind(), "binary_expression" | "boolean_operator");
            if !joins || up.byte_range().len() > 2_000 {
                break;
            }
            around = up;
        }
        let test = self.text(around);
        let other_method = [
            "\"GET\"",
            "'GET'",
            "\"PUT\"",
            "'PUT'",
            "\"DELETE\"",
            "'DELETE'",
        ]
        .iter()
        .any(|method| test.contains(method));
        let posts = !other_method || test.contains("POST");
        *self.compared.entry(path.to_string()).or_default() |= posts;
    }

    fn php_call(
        &mut self,
        node: Node<'a>,
        callee: &str,
        last: &str,
        args: &[Node<'a>],
        first: Option<&str>,
    ) {
        if matches!(callee, "getenv" | "env" | "\\getenv") {
            self.env(first);
        }
        if last == "middleware"
            && args.iter().any(|arg| {
                matches!(
                    self.compact(*arg)
                        .trim_start_matches('[')
                        .trim_matches(['\'', '"', ']'])
                        .split(':')
                        .next(),
                    Some("auth")
                )
            })
        {
            self.hit(node, Hit::Auth(AuthKind::RouteGuard));
        }
        let laravel = callee.starts_with("Route::");
        if laravel
            && matches!(
                last,
                "get"
                    | "post"
                    | "put"
                    | "patch"
                    | "delete"
                    | "options"
                    | "any"
                    | "match"
                    | "resource"
                    | "apiResource"
            )
            && !args.is_empty()
        {
            self.route(R::Laravel, first, matches!(last, "post" | "any"));
        }
    }

    fn python_call(
        &mut self,
        node: Node<'a>,
        callee: &str,
        last: &str,
        args: &[Node<'a>],
        first: Option<&str>,
    ) {
        let keyword = |walk: &Self, name: &str| {
            args.iter()
                .find(|arg| {
                    arg.kind() == "keyword_argument"
                        && arg
                            .child_by_field_name("name")
                            .is_some_and(|key| walk.text(key) == name)
                })
                .and_then(|arg| arg.child_by_field_name("value"))
        };
        match last {
            "getenv" => self.env(first),
            "get" if callee.ends_with("environ.get") => self.env(first),
            "path" | "re_path" | "url"
                if callee == last
                    && first.is_some()
                    && self.imports_any(&["django.urls", "django.conf.urls"]) =>
            {
                let mounts = args
                    .get(1)
                    .is_some_and(|view| self.text(*view).starts_with("include("));
                if !mounts {
                    self.route(R::Django, first, true);
                }
            }
            "register"
                if callee.ends_with("router.register") && self.imports_any(&["rest_framework"]) =>
            {
                self.route(R::Django, first, true);
            }
            "add_url_rule" if self.imports_any(&["flask"]) => self.route(R::Flask, first, true),
            "add_api_route" if self.imports_any(&["fastapi"]) => {
                self.route(R::Fastapi, first, true);
            }
            "every" if callee == "schedule.every" => {
                self.hit(node, Hit::Sched(ScheduleKind::PythonScheduler));
            }
            "client" | "resource"
                if self.imports_any(&["boto3", "aioboto3"]) && first.is_some() =>
            {
                let endpoint = match (first, keyword(self, "endpoint_url")) {
                    (Some("s3"), None) => Endpoint::Own,
                    (Some("s3"), Some(value)) => self.endpoint_value(value, "amazonaws.com"),
                    _ => {
                        self.facts.boto.own += 1;
                        return;
                    }
                };
                self.hit(node, Hit::S3Client);
                record(&mut self.facts.boto, endpoint);
                record(&mut self.facts.s3, endpoint);
            }
            "OpenAI" | "AsyncOpenAI" => {
                let endpoint = match keyword(self, "base_url") {
                    None => Endpoint::Own,
                    Some(value) => self.endpoint_value(value, "openai.com"),
                };
                record(&mut self.facts.openai, endpoint);
            }
            _ => {}
        }
        if keyword(self, "skip_locked").is_some_and(|value| self.text(value) == "True") {
            self.hit(node, Hit::Queue(QueueKind::DatabaseQueue));
        }
    }

    // Other nodes.

    fn js(&mut self, node: Node<'a>) {
        match node.kind() {
            "member_expression" => self.js_member(node),
            "subscript_expression" => {
                let object = node
                    .child_by_field_name("object")
                    .map(|object| self.compact(object))
                    .unwrap_or_default();
                if matches!(
                    object.as_str(),
                    "process.env" | "import.meta.env" | "Bun.env"
                ) {
                    if let Some(index) = node.child_by_field_name("index") {
                        if STRING_KINDS.contains(&index.kind()) {
                            let name = literal(self.text(index));
                            self.env(Some(name));
                        }
                    }
                }
            }
            "variable_declarator" => {
                let from_env = node
                    .child_by_field_name("value")
                    .is_some_and(|value| self.compact(value) == "process.env");
                let pattern = node
                    .child_by_field_name("name")
                    .filter(|name| from_env && name.kind() == "object_pattern");
                if let Some(pattern) = pattern {
                    let mut cursor = pattern.walk();
                    let names: Vec<String> = pattern
                        .named_children(&mut cursor)
                        .filter_map(|child| match child.kind() {
                            "shorthand_property_identifier_pattern" => Some(child),
                            "pair_pattern" => child.child_by_field_name("key"),
                            "object_assignment_pattern" => child.child_by_field_name("left"),
                            _ => None,
                        })
                        .map(|name| self.text(name).to_string())
                        .collect();
                    for name in names {
                        self.env(Some(&name));
                    }
                }
            }
            "pair" => self.js_pair(node),
            "shorthand_property_identifier" if self.text(node) == "proxyConfiguration" => {
                self.hit(node, Hit::Scrape(WebScrapingKind::ProxyConfiguration));
            }
            "binary_expression" => {
                let (Some(left), Some(right)) = (
                    node.child_by_field_name("left"),
                    node.child_by_field_name("right"),
                ) else {
                    return;
                };
                for (path, string) in [(left, right), (right, left)] {
                    if STRING_KINDS.contains(&string.kind()) && is_request_path(&self.compact(path))
                    {
                        let value = literal(self.text(string)).to_string();
                        self.compare(node, &value);
                    }
                }
            }
            "switch_statement" => {
                let on_path = node.child_by_field_name("value").is_some_and(|value| {
                    is_request_path(self.compact(value).trim_matches(['(', ')']))
                });
                let body = node.child_by_field_name("body").filter(|_| on_path);
                if let Some(body) = body {
                    let mut cursor = body.walk();
                    let cases: Vec<Node<'a>> = body.named_children(&mut cursor).collect();
                    for case in cases {
                        if let Some(value) = case.child_by_field_name("value") {
                            if STRING_KINDS.contains(&value.kind()) {
                                let path = literal(self.text(value)).to_string();
                                self.compare(value, &path);
                            }
                        }
                    }
                }
            }
            "decorator" => {
                let text = self.compact(node);
                let name = text
                    .trim_start_matches('@')
                    .split('(')
                    .next()
                    .unwrap_or("")
                    .to_string();
                if matches!(
                    name.as_str(),
                    "Get" | "Post" | "Put" | "Patch" | "Delete" | "All" | "Head" | "Options"
                ) && self.imports_any(&["@nestjs/common"])
                {
                    self.route(
                        R::Nestjs,
                        Some(&text),
                        matches!(name.as_str(), "Post" | "All"),
                    );
                } else if name == "UseGuards" {
                    self.hit(node, Hit::Auth(AuthKind::RouteGuard));
                }
            }
            "export_statement" => self.js_export(node),
            "import_specifier" => {
                let name = node
                    .child_by_field_name("name")
                    .map_or("", |name| self.text(name));
                if matches!(name, "request" | "get") {
                    let module = self
                        .up(node)
                        .and_then(|p| self.up(p))
                        .and_then(|p| self.up(p))
                        .and_then(|statement| statement.child_by_field_name("source"))
                        .map_or("", |source| literal(self.text(source)));
                    if matches!(module, "http" | "https" | "node:http" | "node:https") {
                        self.hit(node, Hit::Http(HttpClientKind::NodeHttp));
                    }
                }
            }
            _ => {}
        }
    }

    fn js_member(&mut self, node: Node<'a>) {
        let (Some(object), Some(property)) = (
            node.child_by_field_name("object"),
            node.child_by_field_name("property"),
        ) else {
            return;
        };
        let object = self.compact(object);
        let property = self.text(property);
        // Only the middleware of Next.js gets this address.
        self.hands_on |= property == "nextUrl";
        match object.as_str() {
            "process" => {
                self.server_marker = true;
                let parent = self.up(node).map_or("", |p| p.kind());
                if property == "env" && parent == "arguments" {
                    self.whole_env = true;
                }
            }
            "process.env" | "Bun.env" => self.env(Some(property)),
            "import.meta.env" => {
                if !matches!(property, "MODE" | "DEV" | "PROD" | "SSR" | "BASE_URL") {
                    self.env(Some(property));
                }
            }
            "window" | "document" => self.ui_marker = true,
            _ => {
                if upper_snake(property) && is_receiver_variable(property) {
                    self.receivers.insert(property.to_string());
                }
                let worker_env = object == "env" || object.ends_with(".env");
                if worker_env && upper_snake(property) {
                    self.seen.worker_env.insert(property.to_string());
                }
                if property == "authorization"
                    && object.ends_with("headers")
                    && self.is_server_code()
                {
                    let assigned = self.up(node).is_some_and(|up| {
                        up.kind() == "assignment_expression"
                            && up.child_by_field_name("left").map(|left| left.id())
                                == Some(node.id())
                    });
                    if !assigned {
                        self.hit(node, Hit::Auth(AuthKind::AuthorizationHeader));
                    }
                }
            }
        }
    }

    fn js_pair(&mut self, node: Node<'a>) {
        let (Some(key), Some(value)) = (
            node.child_by_field_name("key"),
            node.child_by_field_name("value"),
        ) else {
            return;
        };
        let key = literal(self.text(key));
        self.replay_setting(key, literal(self.text(value)), value.kind() == "object");
        match key {
            "proxyConfiguration" => {
                self.hit(node, Hit::Scrape(WebScrapingKind::ProxyConfiguration));
            }
            "skipLocked" if self.text(value) == "true" => {
                self.hit(node, Hit::Queue(QueueKind::DatabaseQueue));
            }
            "repeat" if value.kind() == "object" && self.imports_any(&["bullmq", "bull"]) => {
                self.hit(node, Hit::Sched(ScheduleKind::JsScheduler));
            }
            "dialect" | "driver" if self.file.file_stem().starts_with("drizzle.config") => {
                let hit = match literal(self.text(value)) {
                    "d1-http" => Some(Hit::Db(DatabaseKind::CloudflareD1)),
                    "turso" | "libsql" => Some(Hit::Db(DatabaseKind::Libsql)),
                    "sqlite" => Some(Hit::Orm(Some(DatabaseKind::Sqlite))),
                    "durable-sqlite" => Some(Hit::Db(DatabaseKind::DurableObjectSqlite)),
                    other => driver_hit(other),
                };
                if let Some(hit) = hit {
                    self.hit(node, hit);
                }
            }
            _ if upper_snake(key) => {
                let callee = self
                    .up(node)
                    .and_then(|object| self.up(object))
                    .filter(|list| list.kind() == "arguments")
                    .and_then(|list| self.up(list).map(|call| self.callee(call, list)));
                if callee.is_some_and(|callee| {
                    matches!(last_segment(&callee), "object" | "cleanEnv" | "createEnv")
                }) {
                    self.schema_keys.insert(key.to_string());
                }
            }
            _ => {}
        }
    }

    /// An option of an analytics library: a recording that is on, or input that
    /// it shows.
    fn replay_setting(&mut self, name: &str, value: &str, object: bool) {
        match name {
            "session_recording" => self.facts.replay |= object,
            "disable_session_recording" => self.facts.replay |= value == "false",
            "replaysSessionSampleRate"
            | "replaysOnErrorSampleRate"
            | "sessionReplaySampleRate"
            | "record_sessions_percent" => {
                self.facts.replay |= !value.trim_end_matches(['.', '0']).is_empty();
            }
            "sessionReplay" => self.facts.replay |= value == "true",
            "maskAllInputs" | "maskAllTextInputs" | "mask_all_text_inputs" | "inputSanitizer" => {
                self.unmasked += u64::from(value == "false");
            }
            "defaultPrivacyLevel" => self.unmasked += u64::from(value == "allow"),
            _ => {}
        }
    }

    /// `config.sessionReplay = true` of a mobile library.
    fn assignment(&mut self, node: Node<'a>) {
        let text = self.compact(node);
        if let Some((target, value)) = text.split_once('=') {
            if target.contains('.') {
                self.replay_setting(last_segment(target), value.trim_end_matches(';'), false);
            }
        }
    }

    fn js_export(&mut self, node: Node<'a>) {
        let mut cursor = node.walk();
        let children: Vec<Node<'a>> = node.children(&mut cursor).collect();
        for child in children {
            let mut names: Vec<Node<'a>> = Vec::new();
            match child.kind() {
                "default" => self.default_export = true,
                "function_declaration" => names.extend(child.child_by_field_name("name")),
                "lexical_declaration" => {
                    let mut inner = child.walk();
                    names.extend(
                        child
                            .named_children(&mut inner)
                            .filter_map(|declarator| declarator.child_by_field_name("name")),
                    );
                }
                "export_clause" => {
                    let mut inner = child.walk();
                    names.extend(child.named_children(&mut inner).filter_map(|specifier| {
                        specifier
                            .child_by_field_name("alias")
                            .or_else(|| specifier.child_by_field_name("name"))
                    }));
                }
                _ => {}
            }
            for name in names {
                let name = self.text(name);
                self.hands_on |= matches!(
                    name,
                    "middleware" | "proxy" | "handle" | "onRequest" | "config"
                );
                if name == name.to_ascii_uppercase()
                    && VERBS.contains(&name.to_ascii_lowercase().as_str())
                {
                    self.exported_verbs.insert(name.to_string());
                }
            }
        }
    }

    fn python(&mut self, node: Node<'a>) {
        match node.kind() {
            "decorator" => {
                let Some(inner) = node.named_child(0) else {
                    return;
                };
                let (callee, path) = match self.arguments(inner) {
                    Some(list) => {
                        let args = self.argument_nodes(list);
                        (self.callee(inner, list), self.first_string(&args))
                    }
                    None => (self.compact(inner), None),
                };
                let last = last_segment(&callee);
                if matches!(last, "login_required" | "permission_required") {
                    self.hit(node, Hit::Auth(AuthKind::RouteGuard));
                }
                if callee == "tasks.loop" {
                    self.hit(node, Hit::Sched(ScheduleKind::RecurringTimer));
                }
                if path.is_none() || !callee.contains('.') {
                    return;
                }
                let verb = VERBS.contains(&last);
                if self.imports_any(&["fastapi"])
                    && (verb || last == "api_route" || last == "websocket")
                {
                    self.route(R::Fastapi, path, matches!(last, "post" | "api_route"));
                } else if self.imports_any(&["flask", "quart"]) && (verb || last == "route") {
                    let posts = last == "post"
                        || (last == "route" && {
                            let text = self.text(node);
                            text.contains("POST") || !text.contains("methods")
                        });
                    self.route(R::Flask, path, posts);
                }
            }
            "subscript" => {
                let object = node
                    .child_by_field_name("value")
                    .map(|object| self.compact(object))
                    .unwrap_or_default();
                if matches!(object.as_str(), "os.environ" | "environ") {
                    if let Some(index) = node.child_by_field_name("subscript") {
                        if STRING_KINDS.contains(&index.kind()) {
                            let name = literal(self.text(index));
                            self.env(Some(name));
                        }
                    }
                }
            }
            "comparison_operator" if self.imports_any(&["http.server"]) => {
                let path = node.named_child(0).map(|left| self.compact(left));
                let value = node
                    .named_child(1)
                    .filter(|right| STRING_KINDS.contains(&right.kind()))
                    .map(|right| literal(self.text(right)).to_string());
                if let (Some("self.path"), Some(value)) = (path.as_deref(), value) {
                    self.serves_http = true;
                    self.compare(node, &value);
                }
            }
            "assignment" => {
                let left = node
                    .child_by_field_name("left")
                    .map(|left| self.compact(left))
                    .unwrap_or_default();
                if left == "CELERY_BEAT_SCHEDULE" || left.ends_with(".beat_schedule") {
                    self.hit(node, Hit::Sched(ScheduleKind::CeleryBeat));
                }
            }
            _ => {}
        }
    }

    fn jvm(&mut self, node: Node<'a>) {
        if !matches!(node.kind(), "marker_annotation" | "annotation") {
            return;
        }
        let text = self.compact(node);
        let name = text.trim_start_matches('@').split('(').next().unwrap_or("");
        let name = last_segment(name).to_string();
        match name.as_str() {
            "FeignClient" | "RegisterRestClient" | "HttpExchange" => self.outbound_interface = true,
            "PreAuthorize" | "Secured" | "RolesAllowed" => {
                self.hit(node, Hit::Auth(AuthKind::RouteGuard));
            }
            "GetMapping" | "PostMapping" | "PutMapping" | "PatchMapping" | "DeleteMapping" => {
                self.route(R::Spring, Some(&text), name == "PostMapping");
            }
            "RequestMapping" => {
                let on_method = self
                    .up(node)
                    .and_then(|modifiers| self.up(modifiers))
                    .is_some_and(|item| {
                        matches!(item.kind(), "method_declaration" | "function_declaration")
                    });
                if on_method {
                    let posts = text.contains("POST") || !text.contains("RequestMethod");
                    self.route(R::Spring, Some(&text), posts);
                }
            }
            "GET" | "POST" | "PUT" | "DELETE" | "PATCH" | "HEAD"
                if self.imports_any(&["javax.ws.rs", "jakarta.ws.rs"]) =>
            {
                self.route(R::JaxRs, None, false);
            }
            _ => {}
        }
    }

    fn csharp(&mut self, node: Node<'a>) {
        if node.kind() != "attribute" {
            return;
        }
        let text = self.compact(node);
        let name = text.split('(').next().unwrap_or("");
        match last_segment(name) {
            "HttpGet" | "HttpPut" | "HttpPatch" | "HttpDelete" | "HttpHead" => {
                self.route(R::AspNet, None, false);
            }
            "HttpPost" | "AcceptVerbs" => self.route(R::AspNet, Some(&text), true),
            "Authorize" => self.hit(node, Hit::Auth(AuthKind::RouteGuard)),
            _ => {}
        }
    }

    /// `$_ENV['X']`, `Platform.environment['X']`, a Symfony `#[Route]`, and
    /// `ProcessInfo.processInfo.environment["X"]`.
    fn index_env(&mut self, node: Node<'a>) {
        if self.lang == Lang::Php && node.kind() == "attribute" {
            let text = self.compact(node);
            if text.starts_with("Route(") {
                let posts = text.contains("POST") || !text.contains("methods");
                self.route(R::Symfony, Some(&text), posts);
            }
            return;
        }
        let by_index = matches!(
            node.kind(),
            "subscript_expression" | "index_expression" | "call_expression"
        ) || node.kind().contains("selector")
            || node.kind().contains("subscript");
        if !by_index || self.lang == Lang::Rust {
            return;
        }
        let text = self.compact(node);
        for start in [
            "$_ENV[",
            "Platform.environment[",
            "dotenv.env[",
            "ProcessInfo.processInfo.environment[",
        ] {
            if let Some(rest) = text.strip_prefix(start) {
                let name = rest.split(']').next().unwrap_or("");
                self.env(Some(literal(name)));
            }
        }
    }

    /// What only the whole file decides: file routes, timers, schema keys.
    fn finish(self, component: bool) {
        let Walk {
            file,
            imports,
            seen,
            facts,
            ..
        } = self;
        let has = |names: &[&str]| names.iter().any(|name| imports.contains(*name));
        if self.whole_env {
            seen.env.extend(self.schema_keys);
        }
        if self.lang == Lang::Js {
            let ui = self.ui_marker || has(UI_LIBRARIES);
            let server = scope::in_server_dir(file)
                || self.server_marker
                || has(NODE_BUILTINS)
                || has(SERVER_LIBRARIES);
            for (side, line) in self.timers {
                match side {
                    Side::Browser => {}
                    Side::Unknown if ui => {}
                    Side::Unknown if !server => facts.pending_timers.push(line),
                    Side::Unknown | Side::Server | Side::Markup => {
                        seen.line = line;
                        seen.use_of(Hit::Sched(ScheduleKind::RecurringTimer));
                    }
                }
            }
        }
        // A component is a page or a part of one, never a handler by its path.
        if self.lang == Lang::Js && !component {
            let in_middleware = file.in_dir("middleware") || file.in_dir("middlewares");
            let stem = file.file_stem().to_ascii_lowercase();
            if in_middleware
                && stem
                    .split(|c: char| !c.is_ascii_alphabetic())
                    .any(|w| w == "auth")
            {
                seen.line = 1;
                seen.use_of(Hit::Auth(AuthKind::RouteGuard));
            }
            file_routes(
                file,
                &self.exported_verbs,
                self.default_export,
                self.event_handler,
                facts,
            );
        }
        if self.outbound_interface {
            facts.routes.remove(&R::Spring);
            facts.routes.remove(&R::JaxRs);
            facts.webhooks = 0;
        }
        let answers = self.serves_http && !self.hands_on && !self.event_handler;
        if is_middleware(file) && !answers {
            facts.middleware_paths += self.compared.len() as u64;
        } else if self.serves_http && !self.compared.is_empty() {
            *facts.routes.entry(R::PathComparison).or_default() += self.compared.len() as u64;
            facts.webhooks += self
                .compared
                .iter()
                .filter(|(path, posts)| **posts && names_webhook(path))
                .count() as u64;
        }
        let serves = self.serves_http || self.event_handler || !facts.routes.is_empty();
        facts.signed_webhook = facts.signatures > 0 && facts.webhooks == 0 && serves;
        if facts.outbound_webhooks == 0 {
            let mut names = self.receivers;
            let read = seen.env.iter().chain(&seen.worker_env);
            names.extend(read.filter(|name| is_receiver_variable(name)).cloned());
            facts.outbound_webhooks = names.len() as u64;
        }
        if facts.replay {
            facts.unmasked = self.unmasked;
        }
        // An endpoint read from a variable: a storage host in the file names it.
        if let Some(kind) = seen.storage_host {
            for clients in [&mut facts.s3, &mut facts.boto] {
                if clients.custom.remove(&None) {
                    clients.custom.insert(Some(kind));
                }
            }
        }
    }
}

/// The name or place of a file that runs in front of the routes. A router of
/// its own can have one too: that one answers and passes nothing on.
fn is_middleware(file: &FileInput) -> bool {
    let stem = file.file_stem().to_ascii_lowercase();
    let top = matches!(
        file.dir_names().last().map(String::as_str),
        None | Some("src")
    );
    matches!(stem.as_str(), "middleware" | "_middleware" | "hooks.server")
        || (stem == "proxy" && top)
        || file.in_dir("middleware")
        || file.in_dir("middlewares")
}

#[derive(Clone, Copy)]
enum Endpoint {
    Own,
    Custom(Option<StorageKind>),
    /// Set from a name whose value is not in the call.
    Variable,
    Unknown,
}

fn record(clients: &mut Clients, endpoint: Endpoint) {
    match endpoint {
        Endpoint::Own => clients.own += 1,
        Endpoint::Custom(kind) => {
            clients.custom.insert(kind);
        }
        Endpoint::Variable => {
            clients.custom.insert(None);
        }
        Endpoint::Unknown => clients.unknown += 1,
    }
}

/// Routes declared by where a file sits.
fn file_routes(
    file: &FileInput,
    verbs: &BTreeSet<String>,
    default_export: bool,
    event_handler: bool,
    facts: &mut Facts,
) {
    let dirs = file.dir_names();
    let nested = |a: &str, b: &[&str]| {
        dirs.windows(2)
            .any(|pair| pair[0] == a && b.contains(&pair[1].as_str()))
    };
    let stem = file.file_stem();
    let (framework, count) = if nested("server", &["api", "routes"]) && event_handler {
        (R::Nuxt, 1)
    } else if stem == "+server" {
        (R::Sveltekit, verbs.len() as u64)
    } else if stem == "route" && file.in_dir("app") {
        (R::Nextjs, verbs.len() as u64)
    } else if nested("pages", &["api"]) && default_export && verbs.is_empty() {
        (R::Nextjs, 1)
    } else if file.in_dir("pages") {
        (R::Astro, verbs.len() as u64)
    } else {
        return;
    };
    if count == 0 {
        return;
    }
    *facts.routes.entry(framework).or_default() += count;
    let only_reads = [".get", ".delete", ".put", ".patch"]
        .iter()
        .any(|end| stem.ends_with(end))
        || (!verbs.is_empty() && !verbs.contains("POST") && !verbs.contains("ALL"));
    let in_path = names_webhook(stem) || dirs.iter().any(|dir| names_webhook(dir));
    if in_path && !only_reads {
        facts.webhooks += 1;
    }
}

/// The last name of `a.b`, `a::b` or `$a->b`.
fn last_segment(callee: &str) -> &str {
    callee.rsplit(['.', ':', '>', '\\']).next().unwrap_or("")
}

/// An expression that holds the path of an incoming request.
fn is_request_path(expression: &str) -> bool {
    matches!(
        expression,
        "pathname"
            | "url.pathname"
            | "req.url"
            | "request.url"
            | "req.path"
            | "requestUrl.pathname"
    ) || expression.ends_with("nextUrl.pathname")
}

/// SQL that takes rows no other worker holds: a table used as a queue.
pub(super) fn is_queue_query(sql: &str) -> bool {
    let lower = sql.to_ascii_lowercase();
    lower.contains("skip locked")
        && lower.contains("for update")
        && lower.contains("select")
        && lower.contains("from")
}

/// The words of `webhookUrl`, `WEBHOOK_URL` and `config.webhook_url`, in upper
/// case.
fn words_of(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut before = ' ';
    for c in name.chars() {
        let starts = c.is_ascii_uppercase() && before.is_ascii_lowercase();
        if (starts || !c.is_ascii_alphanumeric()) && words.last().is_some_and(|w| !w.is_empty()) {
            words.push(String::new());
        }
        if c.is_ascii_alphanumeric() {
            if let Some(word) = words.last_mut() {
                word.push(c.to_ascii_uppercase());
            }
        }
        before = c;
    }
    words
}

/// Words of a name about a webhook that is not where one is sent.
const NOT_AN_ADDRESS: &[&str] = &[
    "SECRET",
    "KEY",
    "TOKEN",
    "SIGNING",
    "SIGNATURE",
    "PATH",
    "PORT",
    "ID",
    "ENABLED",
    "VERIFY",
    "ROUTE",
    "HANDLER",
];

/// Words that, after `webhook`, name what arrived there: `webhookEvent`.
const ARRIVED: &[&str] = &[
    "BODY", "DATA", "EVENT", "EVENTS", "MESSAGE", "OBJECT", "PAYLOAD", "REQUEST", "RESPONSE",
    "RESULT", "TYPE",
];

/// True for the name of an address to send a webhook to. A request goes to an
/// address, so `webhook` alone is one there; for any other call it can be the
/// webhook that arrived.
fn names_webhook_address(name: &str, requested: bool) -> bool {
    if name.len() > 200 {
        return false;
    }
    let words = words_of(name);
    let any =
        |words: &[String], list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let webhook = |word: &String| word == "WEBHOOK" || word == "WEBHOOKS";
    let Some(at) = words.iter().position(webhook) else {
        return false;
    };
    let after = &words[at + 1..];
    let alone = after.iter().all(|word| word.is_empty() || webhook(word));
    !any(&words, NOT_AN_ADDRESS)
        && !any(after, ARRIVED)
        && (any(&words, &["URL", "URLS", "URI", "ENDPOINT", "ADDRESS"])
            || any(&words, RECEIVERS)
            || (requested && alone))
}

/// Services that give an address to post messages to.
const RECEIVERS: &[&str] = &[
    "SLACK",
    "DISCORD",
    "TEAMS",
    "MATTERMOST",
    "LARK",
    "FEISHU",
    "DINGTALK",
    "ZAPIER",
    "N8N",
];

/// Words for the product's own end of a webhook.
const OWN_END: &[&str] = &["TELEGRAM", "BOT", "PUBLIC", "OWN", "APP", "SITE", "INBOUND"];

/// `SLACK_WEBHOOK` or `ALERT_WEBHOOK_URL`. `WEBHOOK_URL` alone can be the
/// product's own address, told to a service that calls it.
fn is_receiver_variable(name: &str) -> bool {
    let words = words_of(name);
    let any = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let prefixed = any(&["URL", "URLS"]) && !words[0].starts_with("WEBHOOK") && !any(OWN_END);
    names_webhook_address(name, false) && (any(RECEIVERS) || prefixed)
}

/// True when a variable name marks its value as a credential.
pub(super) fn is_credential_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let words: Vec<&str> = upper.split('_').collect();
    words.iter().any(|word| {
        matches!(
            *word,
            "KEY"
                | "TOKEN"
                | "SECRET"
                | "SECRETS"
                | "PASSWORD"
                | "PASSWD"
                | "PASS"
                | "PASSCODE"
                | "PASSPHRASE"
                | "PIN"
                | "PINCODE"
                | "PWD"
                | "PAT"
                | "CREDENTIAL"
                | "CREDENTIALS"
                | "DSN"
                | "APIKEY"
        )
    }) || words.last() == Some(&"AUTH")
        || upper.contains("CONNECTION_STRING")
        || [
            "DATABASE_URL",
            "DATABASE_URI",
            "DB_URL",
            "REDIS_URL",
            "MONGO_URI",
            "MONGO_URL",
            "MONGODB_URI",
            "MONGODB_URL",
            "POSTGRES_URL",
        ]
        .iter()
        .any(|end| upper.ends_with(end))
}
