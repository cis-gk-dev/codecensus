//! What a package manifest, a project file or an application object shows.

use serde_json::Value;
use tree_sitter::Node;

use super::Found;
use crate::extract::{FileInput, FileKey};
use crate::extractors::parse::syntax_tree;
use crate::extractors::{jsonc::strip_jsonc, manifests::xml};
use crate::report::{ApplicationEvidence as E, ApplicationKind as K};

/// npm packages that render pages, by exact name.
const WEB_PACKAGES: &[&str] = &[
    "next",
    "nuxt",
    "astro",
    "gatsby",
    "react-scripts",
    "@remix-run/react",
    "@sveltejs/kit",
    "@angular/core",
    "@tanstack/react-start",
];

/// Packages that make a framework answer requests. Without one it writes
/// static files.
const SERVER_ADAPTERS: &[&str] = &[
    "@astrojs/node",
    "@astrojs/cloudflare",
    "@astrojs/vercel",
    "@astrojs/netlify",
    "@sveltejs/adapter-auto",
    "@sveltejs/adapter-node",
    "@sveltejs/adapter-cloudflare",
    "@sveltejs/adapter-cloudflare-workers",
    "@sveltejs/adapter-vercel",
    "@sveltejs/adapter-netlify",
    "@angular/ssr",
    "@angular/platform-server",
    "@nguniversal/express-engine",
];

const NEXT_CONFIGS: &[&str] = &[
    "next.config.js",
    "next.config.mjs",
    "next.config.cjs",
    "next.config.ts",
];

const SERVER_PACKAGES: &[&str] = &[
    "express",
    "fastify",
    "koa",
    "hono",
    "elysia",
    "@hapi/hapi",
    "@nestjs/core",
];

/// Packages that answer requests and are not evidence of a service by
/// themselves: with one of them, pages are not all there is.
const OTHER_SERVERS: &[&str] = &[
    "@apollo/server",
    "@fastify/static",
    "@hono/node-server",
    "@koa/router",
    "@nestjs/platform-express",
    "@trpc/server",
    "graphql-yoga",
    "h3",
    "nitropack",
    "polka",
    "restify",
    "serverless-http",
    "socket.io",
    "ws",
];

/// Programs that run a file of the package itself.
const RUNTIMES: &[&str] = &["node", "nodemon", "tsx", "ts-node", "bun", "deno"];

/// Whether the pages of a `package.json` need a server.
#[derive(Default)]
pub(super) enum Pages {
    #[default]
    Unknown,
    Static,
    /// Static when one of these Next.js configs exports.
    Next(Vec<FileKey>),
}

pub(super) fn package_json(file: &FileInput, text: &str, found: &mut Found) -> Pages {
    let Ok(package) = serde_json::from_str::<Value>(text) else {
        return Pages::Unknown;
    };
    let has = |section: &str, name: &str| package.get(section).and_then(|s| s.get(name)).is_some();
    let any = |names: &[&str]| names.iter().any(|name| has("dependencies", name));
    let either = |name: &str| has("dependencies", name) || has("devDependencies", name);
    let has_bin = package.get("bin").is_some_and(|bin| match bin {
        Value::String(path) => !path.is_empty(),
        Value::Object(commands) => !commands.is_empty(),
        _ => false,
    });
    if has_bin {
        found.shows(K::CommandLineTool, E::DeclaredCommand);
    }
    if either("electron") {
        found.shows(K::DesktopApp, E::Electron);
    }
    if any(WEB_PACKAGES)
        || (either("astro") && file.resolve_relative("src/pages/index.astro").is_some())
    {
        found.shows(K::WebApp, E::WebFramework);
    }
    if any(SERVER_PACKAGES) {
        found.shows(K::WebService, E::ServiceFramework);
    }
    if either("vite") && file.resolve_relative("index.html").is_some() {
        found.shows(K::WebApp, E::BundledPage);
    }
    let needs_server = |name: &str| match name {
        "next" | "nuxt" | "@remix-run/react" | "@tanstack/react-start" => true,
        "@sveltejs/kit" => !either("@sveltejs/adapter-static"),
        _ => false,
    };
    let starts_server = package
        .get("scripts")
        .and_then(|scripts| scripts.get("start"))
        .and_then(Value::as_str)
        .and_then(|command| command.split_whitespace().next())
        .is_some_and(|program| RUNTIMES.contains(&program));
    let mut servers = [SERVER_ADAPTERS, SERVER_PACKAGES, OTHER_SERVERS]
        .into_iter()
        .flatten();
    if starts_server || servers.any(|name| either(name)) {
        Pages::Unknown
    } else if either("next") {
        let configs = NEXT_CONFIGS.iter();
        Pages::Next(configs.filter_map(|c| file.resolve_relative(c)).collect())
    } else if WEB_PACKAGES.iter().any(|n| either(n) && needs_server(n)) {
        Pages::Unknown
    } else {
        Pages::Static
    }
}

/// A Next.js config that writes the pages as files, whatever the environment:
/// `output` is `export` with no condition around it.
pub(super) fn exports_pages(file: &FileInput, text: &str) -> bool {
    let grammar = if file.has_extension("ts") || file.has_extension("mts") {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    } else {
        tree_sitter_javascript::LANGUAGE.into()
    };
    let Some(tree) = syntax_tree(file, &grammar) else {
        return false;
    };
    // `'export' as const` is the same text.
    let of = |node: Node<'_>| {
        let text = &text[node.byte_range()];
        let text = text.strip_suffix(" as const").unwrap_or(text);
        text.trim_matches(['"', '\''])
    };
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        let (name, value) = match node.kind() {
            "comment" | "ternary_expression" | "binary_expression" | "if_statement"
            | "switch_statement" | "spread_element" => continue,
            "pair" => ("key", "value"),
            "assignment_expression" => ("left", "right"),
            _ => ("", ""),
        };
        let field = |name| node.child_by_field_name(name).map_or("", of);
        let name = field(name);
        if (name == "output" || name.ends_with(".output")) && field(value) == "export" {
            return true;
        }
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    false
}

/// An Expo `app.json`. Expo builds both platforms unless `platforms` says
/// otherwise.
pub(super) fn app_json(text: &str, found: &mut Found) {
    let Ok(config) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let Some(Value::Object(expo)) = config.get("expo") else {
        return;
    };
    let platforms = expo.get("platforms").and_then(Value::as_array);
    for (name, kind) in [("android", K::AndroidApp), ("ios", K::IosApp)] {
        if platforms.is_none_or(|all| all.iter().any(|p| p == name)) {
            found.shows(kind, E::ExpoConfig);
        }
    }
}

/// A `manifest.json` with `manifest_version` 2 or 3. A web app manifest has no
/// such key.
pub(super) fn extension_manifest(text: &str, found: &mut Found) {
    let version = serde_json::from_str::<Value>(&strip_jsonc(text))
        .ok()
        .and_then(|manifest| manifest.get("manifest_version")?.as_u64());
    if matches!(version, Some(2 | 3)) {
        found.shows(K::BrowserExtension, E::ExtensionManifest);
    }
}

/// The entry file of a Wrangler config with `main`, when the tree holds it.
/// What kind of process it is waits for `fold`, which knows what it exports.
pub(super) fn wrangler(file: &FileInput, text: &str) -> Option<Option<FileKey>> {
    let main = if file.has_extension("toml") {
        let config = toml::from_str::<toml::Table>(text).ok()?;
        config.get("main")?.as_str().unwrap_or("").to_string()
    } else {
        let config = serde_json::from_str::<Value>(&strip_jsonc(text)).ok()?;
        config.get("main")?.as_str().unwrap_or("").to_string()
    };
    Some(file.resolve_relative(&main))
}

pub(super) fn cargo(file: &FileInput, text: &str, found: &mut Found) {
    let Ok(manifest) = toml::from_str::<toml::Table>(text) else {
        return;
    };
    let is_binary = manifest.contains_key("bin") || file.resolve_relative("src/main.rs").is_some();
    let dependencies = manifest.get("dependencies").and_then(toml::Value::as_table);
    let any = |names: &[&str]| {
        dependencies.is_some_and(|all| names.iter().any(|name| all.contains_key(*name)))
    };
    if !is_binary {
        return;
    }
    if any(&["clap"]) {
        found.shows(K::CommandLineTool, E::ArgumentParser);
    }
    if any(&["axum", "actix-web", "rocket", "warp"]) {
        found.shows(K::WebService, E::ServiceFramework);
    }
    if any(&["tauri"]) {
        found.shows(K::DesktopApp, E::Tauri);
    }
}

pub(super) fn pyproject(text: &str, found: &mut Found) {
    let Ok(project) = toml::from_str::<toml::Table>(text) else {
        return;
    };
    let scripts = |path: &[&str]| {
        let mut table = &project;
        for key in path {
            match table.get(*key).and_then(toml::Value::as_table) {
                Some(next) => table = next,
                None => return false,
            }
        }
        !table.is_empty()
    };
    if scripts(&["project", "scripts"]) || scripts(&["tool", "poetry", "scripts"]) {
        found.shows(K::CommandLineTool, E::DeclaredCommand);
    }
}

/// Python classes whose instance is a web application, with the module each
/// comes from.
pub(super) const PYTHON_APPS: &[(&str, &str)] = &[
    ("FastAPI", "fastapi"),
    ("Flask", "flask"),
    ("Quart", "quart"),
    ("Sanic", "sanic"),
    ("Starlette", "starlette"),
    ("Litestar", "litestar"),
];

/// `app = FastAPI(...)`: a call of the class in a file that imports it.
pub(super) fn python(file: &FileInput, text: &str, found: &mut Found) {
    let Some(tree) = syntax_tree(file, &tree_sitter_python::LANGUAGE.into()) else {
        return;
    };
    let mut imported = Vec::new();
    let mut called = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        let of = |field| {
            node.child_by_field_name(field)
                .map_or("", |n| &text[n.byte_range()])
        };
        match node.kind() {
            "import_statement" => imported.push(of("name").split(['.', ' ']).next().unwrap_or("")),
            "import_from_statement" => {
                imported.push(of("module_name").split('.').next().unwrap_or(""));
            }
            "call" => called.push(of("function").rsplit('.').next().unwrap_or("")),
            _ => {}
        }
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    if PYTHON_APPS
        .iter()
        .any(|(class, module)| called.contains(class) && imported.contains(module))
    {
        found.shows(K::WebService, E::ServiceFramework);
    }
}

/// `ProjectTypeGuids` of an ASP.NET web application project.
const WEB_APPLICATION_GUID: &str = "349c5851-65df-11da-9384-00065b846f21";

/// A `.csproj`, `.vbproj`, `.fsproj` or `.vcxproj`.
pub(super) fn dotnet_project(text: &str, found: &mut Found) {
    let Some(doc) = xml::parse(text) else {
        return;
    };
    let root = doc.root_element();
    if root.tag_name().name() != "Project" {
        return;
    }
    let has = |name: &str, test: &dyn Fn(&str) -> bool| {
        doc.descendants()
            .filter(|n| n.tag_name().name() == name)
            .any(|n| n.text().is_some_and(|value| test(value.trim())))
    };
    let is = |name: &str, value: &str| has(name, &|v| v.eq_ignore_ascii_case(value));
    if is("OutputType", "WinExe")
        || (is("ConfigurationType", "Application") && is("SubSystem", "Windows"))
    {
        found.shows(K::WindowsDesktop, E::WindowsExecutable);
    }
    if is("PackAsTool", "true") {
        found.shows(K::CommandLineTool, E::DeclaredCommand);
    }
    if root.attribute("Sdk") == Some("Microsoft.NET.Sdk.Web") {
        found.shows(K::WebService, E::DotnetWebProject);
    } else if has("ProjectTypeGuids", &|v| {
        v.to_ascii_lowercase().contains(WEB_APPLICATION_GUID)
    }) {
        found.shows(K::WebApp, E::DotnetWebProject);
    }
}

pub(super) fn composer(text: &str, found: &mut Found) {
    let Ok(package) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let requires = |name: &&str| package.get("require").and_then(|r| r.get(name)).is_some();
    if [
        "laravel/framework",
        "symfony/framework-bundle",
        "cakephp/cakephp",
        "codeigniter4/framework",
    ]
    .iter()
    .any(requires)
    {
        found.shows(K::WebApp, E::WebFramework);
    }
}

pub(super) fn gemfile(text: &str, found: &mut Found) {
    let declares = |name: &str| {
        text.lines().any(|line| {
            line.trim()
                .strip_prefix("gem ")
                .and_then(|rest| rest.trim_start().get(1..))
                .and_then(|rest| rest.strip_prefix(name))
                .is_some_and(|rest| rest.starts_with(['"', '\'']))
        })
    };
    if declares("rails") {
        found.shows(K::WebApp, E::WebFramework);
    }
    if declares("sinatra") {
        found.shows(K::WebService, E::ServiceFramework);
    }
}
