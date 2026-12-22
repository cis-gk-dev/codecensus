//! Application targets: what the tree builds, by kind.
//!
//! Every rule reads one file that a build, a store or a runtime also reads: a
//! manifest, a project file, an entry point. A dependency alone counts only
//! when the package is not a development one, and a library never counts as an
//! application because of what it could be used for. A kind with no such file
//! is reported with zero files. `report::ApplicationEvidence` lists the rules.
//!
//! Left out: files in the `test` and `content` roles (`super::role`), vendored,
//! generated and ignored files. Not known: Go programs, tvOS, watchOS and
//! visionOS applications, and scripts that no manifest declares.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::manifests::{gradle, xml};
use super::role::role_of;
use crate::extract::{Extractor, Failure, FileInput, FileKey, Scan, Version};
use crate::report::{
    ApplicationEvidence as E, ApplicationKind as K, ApplicationTarget, ApplicationVersion as V,
    CodeRole, Origin, Sections, WorkerHandler,
};

mod apple;
mod flutter;
mod packages;
mod worker;

pub struct TargetsExtractor;

/// What one file shows.
#[derive(Default)]
struct Found {
    evidence: BTreeMap<(K, E), u64>,
    versions: BTreeSet<(K, V, Version)>,
}

impl Found {
    fn shows(&mut self, kind: K, evidence: E) {
        *self.evidence.entry((kind, evidence)).or_default() += 1;
    }

    fn version(&mut self, kind: K, version: V, value: &str) {
        if let Some(value) = Version::parse(value.trim()) {
            self.versions.insert((kind, version, value));
        }
    }
}

pub struct Partial {
    root: usize,
    found: Found,
    /// The build files that may make the module of this `AndroidManifest.xml`
    /// a library.
    module: Vec<FileKey>,
    /// This build file, when it applies the Android library plugin.
    android_library: Option<FileKey>,
    package: Option<apple::SwiftPackage>,
    /// A SwiftUI `App` whose platform only a `Package.swift` can tell.
    unplaced_app: bool,
    pages: packages::Pages,
    /// This Next.js config, when it writes the pages as files.
    exports_pages: Option<FileKey>,
    /// The Wrangler configs beside this `package.json`.
    beside: Vec<FileKey>,
    key: FileKey,
    /// A Wrangler config with `main`, and its entry file when it exists.
    worker: Option<Option<FileKey>>,
    /// The handlers this file exports, when it can be a Worker's entry.
    handlers: Option<(FileKey, BTreeSet<WorkerHandler>)>,
    flutter: flutter::Signs,
}

/// The files that can show an application, by name. Source files qualify only
/// when the text holds the name of an entry point.
fn is_candidate(file: &FileInput, text: &str) -> bool {
    let name = file.name_lowercase();
    let any = |extensions: &[&str]| extensions.iter().any(|e| file.has_extension(e));
    match name.as_str() {
        "androidmanifest.xml"
        | "project.pbxproj"
        | "package.swift"
        | "package.json"
        | "app.json"
        | "tauri.conf.json"
        | "wrangler.toml"
        | "wrangler.json"
        | "wrangler.jsonc"
        | "cargo.toml"
        | "pyproject.toml"
        | "setup.py"
        | "setup.cfg"
        | "manage.py"
        | "web.xml"
        | "composer.json"
        | "gemfile"
        | "build.gradle"
        | "build.gradle.kts"
        | "index.html"
        | "main.cpp"
        | "main.swift" => return true,
        _ => {}
    }
    if name.starts_with("next.config.") || flutter::wants(file, text) || worker::wants(file, text) {
        return true;
    }
    name.ends_with("info.plist")
        || is_extension_manifest(&name)
        || any(&["csproj", "vbproj", "fsproj", "vcxproj"])
        || (any(&["swift"])
            && ["@main", "@NSApplicationMain", "@UIApplicationMain"]
                .iter()
                .any(|mark| text.contains(mark)))
        || (any(&["py"])
            && packages::PYTHON_APPS
                .iter()
                .any(|(class, _)| text.contains(class)))
        || (any(&["java", "kt"]) && text.contains("@SpringBootApplication"))
}

/// `manifest.json`, `manifest.chrome.json`, `manifest-firefox.json`.
fn is_extension_manifest(name: &str) -> bool {
    name.strip_prefix("manifest")
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '-', '_']))
}

fn is_spring_boot_application(text: &str) -> bool {
    text.lines()
        .any(|line| line.trim_start().starts_with("@SpringBootApplication"))
}

/// An `AndroidManifest.xml` that declares an application. The manifest of a
/// build variant is merged into the one in `src/main`, so it does not count.
fn android_manifest(file: &FileInput, text: &str, found: &mut Found) {
    let in_main = file.dir_names().last().is_some_and(|d| d == "main");
    if !in_main
        && file
            .resolve_relative("../main/AndroidManifest.xml")
            .is_some()
    {
        return;
    }
    let Some(doc) = xml::parse(text) else {
        return;
    };
    let root = doc.root_element();
    if !root.children().any(|n| n.has_tag_name("application")) {
        return;
    }
    found.shows(K::AndroidApp, E::AndroidManifest);
    for sdk in root.children().filter(|n| n.has_tag_name("uses-sdk")) {
        for attribute in sdk.attributes() {
            let version = match attribute.name() {
                "minSdkVersion" => V::AndroidMinSdk,
                "targetSdkVersion" => V::AndroidTargetSdk,
                _ => continue,
            };
            found.version(K::AndroidApp, version, attribute.value());
        }
    }
}

impl Extractor for TargetsExtractor {
    type Partial = Partial;

    fn name(&self) -> &'static str {
        "targets"
    }

    fn wants(&self, file: &FileInput) -> bool {
        file.origin() == Origin::FirstParty
            && !file.is_gitignored()
            && file.text().is_some_and(|text| is_candidate(file, text))
            && !matches!(role_of(file), CodeRole::Test | CodeRole::Content)
    }

    fn extract(&self, file: &FileInput) -> Result<Partial, Failure> {
        let text = file.text().ok_or_else(Failure::internal)?;
        let mut partial = Partial {
            root: file.root_index(),
            found: Found::default(),
            module: Vec::new(),
            android_library: None,
            package: None,
            unplaced_app: false,
            pages: packages::Pages::default(),
            exports_pages: None,
            beside: Vec::new(),
            key: file.key(),
            worker: None,
            handlers: worker::handlers(file, text).map(|handlers| (file.key(), handlers)),
            flutter: flutter::read(file, text),
        };
        let found = &mut partial.found;
        let name = file.name_lowercase();
        match name.as_str() {
            "androidmanifest.xml" => {
                android_manifest(file, text, found);
                partial.module = [
                    "build.gradle",
                    "build.gradle.kts",
                    "../../build.gradle",
                    "../../build.gradle.kts",
                ]
                .iter()
                .filter_map(|build| file.resolve_relative(build))
                .collect();
            }
            "build.gradle" | "build.gradle.kts" => {
                partial.android_library = gradle::applied_plugins(text)
                    .contains("com.android.library")
                    .then(|| file.key());
            }
            "project.pbxproj" => apple::xcode_project(text, found),
            "package.swift" => partial.package = apple::swift_package(text),
            "package.json" => {
                partial.pages = packages::package_json(file, text, found);
                partial.beside = ["wrangler.toml", "wrangler.json", "wrangler.jsonc"]
                    .iter()
                    .filter_map(|config| file.resolve_relative(config))
                    .collect();
            }
            "app.json" => packages::app_json(text, found),
            "tauri.conf.json" => found.shows(K::DesktopApp, E::Tauri),
            "wrangler.toml" | "wrangler.json" | "wrangler.jsonc" => {
                partial.worker = packages::wrangler(file, text);
            }
            "cargo.toml" => packages::cargo(file, text, found),
            "pyproject.toml" => packages::pyproject(text, found),
            "setup.py" | "setup.cfg" if text.contains("console_scripts") => {
                found.shows(K::CommandLineTool, E::DeclaredCommand);
            }
            "manage.py" if text.contains("DJANGO_SETTINGS_MODULE") => {
                found.shows(K::WebApp, E::WebFramework);
            }
            "web.xml" if file.in_dir("WEB-INF") => found.shows(K::WebApp, E::ServletDescriptor),
            "composer.json" => packages::composer(text, found),
            "gemfile" => packages::gemfile(text, found),
            "index.html"
                if file.dir_names().is_empty()
                    && file.resolve_relative("package.json").is_none() =>
            {
                found.shows(K::WebApp, E::StaticPage);
            }
            "main.cpp"
                if file
                    .dir_names()
                    .ends_with(&["windows".into(), "runner".into()]) =>
            {
                found.shows(K::WindowsDesktop, E::FlutterRunner);
            }
            _ if name.starts_with("next.config.") => {
                partial.exports_pages = packages::exports_pages(file, text).then(|| file.key());
            }
            _ if name.ends_with("info.plist") => apple::info_plist(text, found),
            _ if is_extension_manifest(&name) => packages::extension_manifest(text, found),
            _ if name.ends_with("proj") => packages::dotnet_project(text, found),
            _ if name.ends_with(".swift") => {
                partial.unplaced_app = apple::swift_entry(file, text, found);
            }
            _ if name.ends_with(".py") => packages::python(file, text, found),
            _ if (name.ends_with(".java") || name.ends_with(".kt"))
                && is_spring_boot_application(text) =>
            {
                found.shows(K::WebService, E::SpringBootApplication);
            }
            _ => {}
        }
        Ok(partial)
    }

    fn finish(&self, partials: Vec<Partial>, _: &Scan, report: &mut Sections) {
        let handlers = &mut report.inventory.worker_handlers;
        for handler in WorkerHandler::ALL {
            handlers.entry(handler).or_default();
        }
        for (_, exported) in entries(&partials) {
            for handler in exported {
                *handlers.entry(*handler).or_default() += 1;
            }
        }
        fold(partials, &mut report.inventory.application_targets);
    }
}

/// The entry files that Wrangler configs name, with the handlers they export.
fn entries(partials: &[Partial]) -> HashMap<FileKey, &BTreeSet<WorkerHandler>> {
    let named: BTreeSet<FileKey> = partials.iter().filter_map(|p| p.worker?).collect();
    partials
        .iter()
        .filter_map(|p| p.handlers.as_ref())
        .filter(|(key, _)| named.contains(key))
        .map(|(key, handlers)| (*key, handlers))
        .collect()
}

fn fold(mut partials: Vec<Partial>, targets: &mut BTreeMap<K, ApplicationTarget>) {
    for kind in K::ALL {
        targets.entry(kind).or_default();
    }
    let answers: HashMap<FileKey, bool> = entries(&partials)
        .into_iter()
        .map(|(key, handlers)| (key, handlers.contains(&WorkerHandler::Fetch)))
        .collect();
    let mut servers = BTreeSet::new();
    for partial in &mut partials {
        if let Some(entry) = partial.worker {
            let answers = entry.and_then(|key| answers.get(&key)).unwrap_or(&true);
            let kind = if *answers {
                servers.insert(partial.key);
                K::WebService
            } else {
                K::EventWorker
            };
            partial.found.shows(kind, E::WorkerConfig);
        }
    }
    let libraries: BTreeSet<FileKey> = partials.iter().filter_map(|p| p.android_library).collect();
    let exports: BTreeSet<FileKey> = partials.iter().filter_map(|p| p.exports_pages).collect();
    let templates = flutter::Templates::of(partials.iter().map(|p| (p.root, &p.flutter)));
    let mut packages: HashMap<usize, apple::SwiftPackage> = HashMap::new();
    for partial in &partials {
        if let Some(package) = &partial.package {
            let all = packages.entry(partial.root).or_default();
            all.ios |= package.ios;
            all.macos |= package.macos;
        }
    }
    for mut partial in partials {
        if partial.module.iter().any(|build| libraries.contains(build)) {
            continue;
        }
        if partial.unplaced_app {
            match packages.get(&partial.root).map(|p| (p.ios, p.macos)) {
                Some((true, false)) => partial.found.shows(K::IosApp, E::SwiftAppEntry),
                Some((false, true)) => partial.found.shows(K::MacosApp, E::SwiftAppEntry),
                _ => {}
            }
        }
        if templates.is_unused(partial.root, &partial.flutter) {
            let kinds: BTreeSet<K> = partial
                .found
                .evidence
                .keys()
                .map(|(kind, _)| *kind)
                .collect();
            for kind in kinds {
                targets.entry(kind).or_default().possible_files += 1;
            }
            continue;
        }
        let serves_files = match &partial.pages {
            packages::Pages::Unknown => false,
            _ if partial.beside.iter().any(|key| servers.contains(key)) => false,
            packages::Pages::Static => true,
            packages::Pages::Next(configs) => configs.iter().any(|key| exports.contains(key)),
        };
        let mut last = None;
        for ((kind, evidence), n) in partial.found.evidence {
            let target = targets.entry(kind).or_default();
            if last != Some(kind) {
                target.files += 1;
                let is_static = evidence == E::StaticPage || serves_files;
                target.without_backend_files += u64::from(kind == K::WebApp && is_static);
            }
            last = Some(kind);
            *target.evidence.entry(evidence).or_default() += n;
        }
        for (kind, version, value) in partial.found.versions {
            let target = targets.entry(kind).or_default();
            target.versions.entry(version).or_default().insert(value);
        }
    }
}

#[cfg(test)]
mod tests;
