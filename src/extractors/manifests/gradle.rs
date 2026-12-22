//! Gradle build scripts, read as text and never evaluated.
//!
//! A tokenizer turns Groovy or Kotlin DSL into words, strings, numbers and
//! symbols, and a small statement walker follows the block structure
//! (`dependencies { ... }`, `repositories { ... }`, `plugins { ... }`). Only
//! the declarations that are written out as literals are read. Anything built
//! by code (a version computed in a function, a URL from a variable, a version
//! catalog reference) is not evaluated: a version that needs it is
//! `unresolved`, a repository URL that needs it is `custom`.

use std::collections::{BTreeSet, HashMap};

use crate::extract::{FileInput, FileKey, PackageSystem, RegistryKind};
use crate::report::{BuildSystem, DependencyRole, RegistrySource, RuntimeKind, Scope};

use super::model::{Links, Project, RawDep, RawRepo, RawRuntime};

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    Str(String),
    Num(String),
    Sym(char),
    Nl,
}

fn tokenize(text: &str) -> Vec<Tok> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            '\n' => {
                tokens.push(Tok::Nl);
                i += 1;
            }
            c if c.is_whitespace() => i += 1,
            '/' if next == Some('/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if next == Some('*') => {
                i += 2;
                while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
            }
            '\'' | '"' => {
                let triple = chars.get(i + 1) == Some(&c) && chars.get(i + 2) == Some(&c);
                i += if triple { 3 } else { 1 };
                let mut value = String::new();
                while i < chars.len() {
                    if chars[i] == '\\' {
                        value.extend(chars.get(i + 1));
                        i += 2;
                    } else if triple && chars[i..].starts_with(&[c, c, c]) {
                        i += 3;
                        break;
                    } else if !triple && chars[i] == c {
                        i += 1;
                        break;
                    } else {
                        value.push(chars[i]);
                        i += 1;
                    }
                }
                tokens.push(Tok::Str(value));
            }
            '`' => {
                let end = chars[i + 1..].iter().position(|&x| x == '`');
                let end = end.map_or(chars.len(), |e| i + 1 + e);
                tokens.push(Tok::Word(chars[i + 1..end].iter().collect()));
                i = end + 1;
            }
            c if c.is_ascii_digit() => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                tokens.push(Tok::Num(chars[start..i].iter().collect()));
            }
            c if c.is_alphabetic() || c == '_' || c == '$' => {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_alphanumeric() || matches!(chars[i], '_' | '$' | '.'))
                {
                    i += 1;
                }
                tokens.push(Tok::Word(chars[start..i].iter().collect()));
            }
            c => {
                tokens.push(Tok::Sym(c));
                i += 1;
            }
        }
    }
    tokens
}

/// Walks the token stream, calling `on_open(head)` and `on_statement(tokens)`
/// in source order and `on_close()` at each `}`.
trait Visitor {
    fn statement(&mut self, stack: &[String], tokens: &[Tok]);
    fn open(&mut self, stack: &[String], head: &[Tok]);
    fn close(&mut self, stack: &[String]);
}

fn walk(tokens: &[Tok], visitor: &mut impl Visitor) {
    let mut stack: Vec<String> = Vec::new();
    let mut current: Vec<Tok> = Vec::new();
    let mut parens = 0usize;
    for token in tokens {
        match token {
            Tok::Sym('(') | Tok::Sym('[') => {
                parens += 1;
                current.push(token.clone());
            }
            Tok::Sym(')') | Tok::Sym(']') => {
                parens = parens.saturating_sub(1);
                current.push(token.clone());
            }
            Tok::Sym('{') if parens == 0 => {
                visitor.open(&stack, &current);
                let name = current.iter().find_map(|t| match t {
                    Tok::Word(w) => Some(w.clone()),
                    _ => None,
                });
                stack.push(name.unwrap_or_default());
                current.clear();
            }
            Tok::Sym('}') if parens == 0 => {
                if !current.is_empty() {
                    visitor.statement(&stack, &current);
                    current.clear();
                }
                visitor.close(&stack);
                stack.pop();
            }
            Tok::Nl | Tok::Sym(';') if parens == 0 => {
                if current.last() != Some(&Tok::Sym(',')) && !current.is_empty() {
                    visitor.statement(&stack, &current);
                    current.clear();
                }
            }
            Tok::Nl => {}
            other => current.push(other.clone()),
        }
    }
    if !current.is_empty() {
        visitor.statement(&stack, &current);
    }
}

fn strings(tokens: &[Tok]) -> impl Iterator<Item = &str> {
    tokens.iter().filter_map(|t| match t {
        Tok::Str(s) => Some(s.as_str()),
        _ => None,
    })
}

fn first_word(tokens: &[Tok]) -> Option<&str> {
    match tokens.first() {
        Some(Tok::Word(w)) => Some(w),
        _ => None,
    }
}

fn last_segment(word: &str) -> &str {
    word.rsplit('.').next().unwrap_or(word)
}

/// The value of a `key: 'x'` or `key = 'x'` named argument.
fn named<'a>(tokens: &'a [Tok], key: &str) -> Option<&'a str> {
    tokens.windows(3).find_map(|w| match w {
        [Tok::Word(k), Tok::Sym(':' | '='), Tok::Str(v)] if k == key => Some(v.as_str()),
        _ => None,
    })
}

fn scope_of(configuration: &str) -> Scope {
    let lower = configuration.to_ascii_lowercase();
    if lower.starts_with("test") || lower.contains("androidtest") {
        Scope::Test
    } else if matches!(lower.as_str(), "annotationprocessor" | "kapt" | "ksp") {
        Scope::AnnotationProcessor
    } else if lower.starts_with("compileonly") || lower.starts_with("provided") {
        Scope::Provided
    } else if lower.starts_with("runtime") {
        Scope::Runtime
    } else if matches!(lower.as_str(), "implementation" | "api" | "compile") {
        Scope::Compile
    } else {
        Scope::Other
    }
}

/// `JavaVersion.VERSION_1_8` is `1.8`, `VERSION_17` is `17`. A string or a
/// number is itself.
fn java_level(tokens: &[Tok]) -> Option<String> {
    tokens.iter().skip(1).find_map(|t| match t {
        Tok::Str(s) | Tok::Num(s) => Some(s.clone()),
        Tok::Word(w) => w
            .rsplit_once("VERSION_")
            .map(|(_, level)| level.replace('_', ".")),
        _ => None,
    })
}

/// The Kotlin and Android levels a statement sets: `jvmTarget = "17"`,
/// `jvmTarget.set(JvmTarget.JVM_17)`, `jvmToolchain(17)`, `minSdk = 24` and
/// `targetSdkVersion 34`.
fn kotlin_android_level(head: &str, tokens: &[Tok]) -> Option<RawRuntime> {
    let level = |tokens: &[Tok]| {
        tokens.iter().skip(1).find_map(|t| match t {
            Tok::Str(s) | Tok::Num(s) => Some(s.clone()),
            Tok::Word(w) => w
                .rsplit_once("JVM_")
                .map(|(_, level)| level.replace('_', ".")),
            _ => None,
        })
    };
    let number = |tokens: &[Tok]| {
        tokens.iter().skip(1).find_map(|t| match t {
            Tok::Num(n) => Some(n.clone()),
            _ => None,
        })
    };
    let (kind, value) = match last_segment(head.strip_suffix(".set").unwrap_or(head)) {
        "jvmTarget" => (RuntimeKind::KotlinJvmTarget, level(tokens)),
        "jvmToolchain" => (RuntimeKind::Toolchain, number(tokens)),
        "minSdk" | "minSdkVersion" => (RuntimeKind::AndroidMinSdk, number(tokens)),
        "targetSdk" | "targetSdkVersion" => (RuntimeKind::AndroidTargetSdk, number(tokens)),
        _ => return None,
    };
    Some(RawRuntime {
        kind,
        value: value?,
    })
}

struct Reader {
    is_settings: bool,
    project: Project,
    repo_url: Option<String>,
    repo_open: bool,
    included: Vec<String>,
    /// Plugin ids applied to this build: in `plugins { ... }` without
    /// `apply false`, or with `apply plugin:`.
    applied: BTreeSet<String>,
}

impl Reader {
    fn source(&self) -> RegistrySource {
        if self.is_settings {
            RegistrySource::Settings
        } else {
            RegistrySource::Project
        }
    }

    fn push_repo(&mut self, kind: RegistryKind) {
        let source = self.source();
        self.project.repos.push(RawRepo { kind, source });
    }

    fn dependency(&mut self, stack: &[String], tokens: &[Tok]) {
        let Some(configuration) = first_word(tokens) else {
            return;
        };
        let rest = &tokens[1..];
        let rest = match rest.first() {
            Some(Tok::Sym('(')) => &rest[1..],
            _ => rest,
        };
        let in_buildscript = stack.iter().any(|s| s == "buildscript");
        let wrapped_platform = matches!(
            rest.first(),
            Some(Tok::Word(w)) if w == "platform" || w == "enforcedPlatform"
        );
        let (role, scope) = if in_buildscript {
            (DependencyRole::BuildScript, Scope::Other)
        } else if wrapped_platform {
            (DependencyRole::Bom, Scope::Import)
        } else {
            (DependencyRole::Dependency, scope_of(configuration))
        };
        match rest.first() {
            Some(Tok::Word(w)) if w == "files" || w == "fileTree" => {
                self.project.local_file_deps += 1;
                return;
            }
            Some(Tok::Word(w)) if w == "project" => return,
            _ => {}
        }
        if let (Some(Tok::Word(w)), Some(Tok::Sym('(')), Some(Tok::Str(module))) =
            (rest.first(), rest.get(1), rest.get(2))
        {
            if w == "kotlin" {
                self.project.deps.push(RawDep {
                    features: 0,
                    system: PackageSystem::Maven,
                    role,
                    scope,
                    group: Some("org.jetbrains.kotlin".to_string()),
                    name: format!("kotlin-{module}"),
                    version: rest.iter().skip(4).find_map(|t| match t {
                        Tok::Str(v) => Some(v.clone()),
                        _ => None,
                    }),
                });
                return;
            }
        }
        if let Some(name) = named(rest, "name") {
            self.project.deps.push(RawDep {
                features: 0,
                system: PackageSystem::Maven,
                role,
                scope,
                group: named(rest, "group").map(str::to_string),
                name: name.to_string(),
                version: named(rest, "version").map(str::to_string),
            });
            return;
        }
        for coordinate in strings(rest).filter(|s| s.contains(':')) {
            let mut parts = coordinate.split(':');
            let (Some(group), Some(name)) = (parts.next(), parts.next()) else {
                continue;
            };
            if group.is_empty() || name.is_empty() {
                continue;
            }
            let version = parts
                .next()
                .map(|v| v.split('@').next().unwrap_or(v).to_string())
                .filter(|v| !v.is_empty());
            if (group, name) == ("com.android.tools.build", "gradle") {
                self.plugin_version(Some(RuntimeKind::AndroidGradlePlugin), version.as_deref());
            }
            self.project.deps.push(RawDep {
                features: 0,
                system: PackageSystem::Maven,
                role,
                scope,
                group: Some(group.to_string()),
                name: name.split('@').next().unwrap_or(name).to_string(),
                version,
            });
        }
    }

    fn plugin(&mut self, tokens: &[Tok]) {
        let Some(head) = first_word(tokens) else {
            return;
        };
        let name = match head {
            "id" => strings(tokens).next().map(str::to_string),
            "kotlin" => strings(tokens)
                .next()
                .map(|s| format!("org.jetbrains.kotlin.{s}")),
            "alias" | "version" | "apply" => None,
            other => Some(other.to_string()),
        };
        let Some(name) = name else { return };
        let kotlin_plugin = name.starts_with("org.jetbrains.kotlin.");
        let not_applied = tokens
            .windows(2)
            .any(|w| matches!(w, [Tok::Word(a), Tok::Word(f)] if a == "apply" && f == "false"));
        if !not_applied {
            self.applied.insert(name.clone());
        }
        let version = tokens
            .iter()
            .position(|t| matches!(t, Tok::Word(w) if w == "version"))
            .map(|at| match tokens.get(at + 1) {
                Some(Tok::Str(v)) => v.clone(),
                _ => "$unresolved".to_string(),
            });
        let kind = if kotlin_plugin {
            Some(RuntimeKind::KotlinVersion)
        } else {
            name.starts_with("com.android.")
                .then_some(RuntimeKind::AndroidGradlePlugin)
        };
        self.plugin_version(kind, version.as_deref());
        self.project.deps.push(RawDep {
            features: 0,
            system: PackageSystem::GradlePlugin,
            role: DependencyRole::Plugin,
            scope: Scope::Other,
            group: None,
            name,
            version,
        });
    }

    /// The first literal version of the Kotlin and of the Android plugin.
    fn plugin_version(&mut self, kind: Option<RuntimeKind>, version: Option<&str>) {
        let (Some(kind), Some(version)) = (kind, version) else {
            return;
        };
        let runtimes = &mut self.project.runtimes;
        if !version.contains('$') && !runtimes.iter().any(|r| r.kind == kind) {
            runtimes.push(RawRuntime {
                kind,
                value: version.to_string(),
            });
        }
    }

    fn repository(&mut self, tokens: &[Tok]) {
        match first_word(tokens) {
            Some("mavenCentral") => self.push_repo(RegistryKind::MavenCentral),
            Some("jcenter") => self.push_repo(RegistryKind::Jcenter),
            Some("google") => self.push_repo(RegistryKind::GoogleMaven),
            Some("mavenLocal") => self.push_repo(RegistryKind::MavenLocal),
            Some("gradlePluginPortal") => self.push_repo(RegistryKind::GradlePluginPortal),
            Some("maven") | Some("ivy") if tokens.len() > 1 => {
                let url = named(tokens, "url").or_else(|| strings(tokens).next());
                self.push_repo(url.map_or(RegistryKind::Custom, RegistryKind::from_url));
            }
            _ => {}
        }
    }

    fn assignment(&mut self, tokens: &[Tok]) {
        let tokens = match first_word(tokens) {
            Some("def" | "val" | "var" | "String" | "final") => &tokens[1..],
            _ => tokens,
        };
        let (name, value) = match tokens {
            [Tok::Word(name), Tok::Sym('='), Tok::Str(v) | Tok::Num(v)] => (name, v),
            [Tok::Word(name), Tok::Str(v)] if name == "group" || name == "version" => (name, v),
            _ => return,
        };
        let key = name
            .strip_prefix("ext.")
            .or_else(|| name.strip_prefix("project."))
            .unwrap_or(name);
        match key {
            "group" => self.project.group = Some(value.clone()),
            "version" => self.project.version = Some(value.clone()),
            _ => {}
        }
        self.project.props.insert(key.to_string(), value.clone());
    }

    fn runtime(&mut self, tokens: &[Tok]) {
        let Some(head) = first_word(tokens) else {
            return;
        };
        if let Some(level) = tokens.windows(3).find_map(|w| match w {
            [Tok::Word(w), Tok::Sym('('), Tok::Num(n) | Tok::Str(n)]
                if w.ends_with("JavaLanguageVersion.of") =>
            {
                Some(n.clone())
            }
            _ => None,
        }) {
            self.project.runtimes.push(RawRuntime {
                kind: RuntimeKind::Toolchain,
                value: level,
            });
            return;
        }
        if let Some(runtime) = kotlin_android_level(head, tokens) {
            self.project.runtimes.push(runtime);
            return;
        }
        let kind = match last_segment(head) {
            "sourceCompatibility" => RuntimeKind::Source,
            "targetCompatibility" => RuntimeKind::Target,
            _ => match head {
                "options.release" | "release" | "options.release.set" | "release.set" => {
                    RuntimeKind::Release
                }
                _ => return,
            },
        };
        let level = if kind == RuntimeKind::Release {
            tokens.iter().skip(1).find_map(|t| match t {
                Tok::Num(n) => Some(n.clone()),
                _ => None,
            })
        } else {
            java_level(tokens)
        };
        if let Some(value) = level {
            self.project.runtimes.push(RawRuntime { kind, value });
        }
    }

    fn apply_plugin(&mut self, tokens: &[Tok]) {
        if first_word(tokens) == Some("apply") {
            if let Some(name) = named(tokens, "plugin") {
                self.applied.insert(name.to_string());
                self.project.deps.push(RawDep {
                    features: 0,
                    system: PackageSystem::GradlePlugin,
                    role: DependencyRole::Plugin,
                    scope: Scope::Other,
                    group: None,
                    name: name.to_string(),
                    version: None,
                });
            }
        }
    }
}

impl Visitor for Reader {
    fn statement(&mut self, stack: &[String], tokens: &[Tok]) {
        let top = stack.last().map(String::as_str);
        if self.is_settings && first_word(tokens) == Some("include") {
            self.included.extend(strings(tokens).map(str::to_string));
            return;
        }
        if self.repo_open && top.is_some_and(|t| matches!(t, "maven" | "ivy" | "flatDir")) {
            if matches!(first_word(tokens), Some("url" | "setUrl")) {
                self.repo_url = strings(tokens).next().map(str::to_string);
            }
            return;
        }
        match top {
            Some("dependencies") => self.dependency(stack, tokens),
            Some("repositories") => self.repository(tokens),
            Some("plugins") => self.plugin(tokens),
            _ => {
                self.apply_plugin(tokens);
                self.assignment(tokens);
                self.runtime(tokens);
            }
        }
    }

    fn open(&mut self, stack: &[String], head: &[Tok]) {
        if !head.is_empty() {
            self.statement(stack, head);
        }
        let top = stack.last().map(String::as_str);
        if top == Some("repositories")
            && head.len() == 1
            && matches!(first_word(head), Some("maven" | "ivy" | "flatDir"))
        {
            self.repo_open = true;
            self.repo_url = None;
        }
    }

    fn close(&mut self, stack: &[String]) {
        let closing = stack.last().map(String::as_str);
        let parent = stack.len().checked_sub(2).map(|i| stack[i].as_str());
        if self.repo_open
            && parent == Some("repositories")
            && matches!(closing, Some("maven" | "ivy" | "flatDir"))
        {
            self.repo_open = false;
            let kind = match (&self.repo_url, closing) {
                (Some(url), _) => RegistryKind::from_url(url),
                (None, Some("flatDir")) => RegistryKind::Local,
                (None, _) => RegistryKind::Custom,
            };
            self.push_repo(kind);
        }
    }
}

fn read(system: BuildSystem, is_settings: bool, text: &str) -> Reader {
    let mut reader = Reader {
        is_settings,
        project: Project::new(system),
        repo_url: None,
        repo_open: false,
        included: Vec::new(),
        applied: BTreeSet::new(),
    };
    walk(&tokenize(text), &mut reader);
    reader
}

/// A `build.gradle` or `build.gradle.kts`.
pub(super) fn build(file: &FileInput, kotlin: bool, text: &str) -> Project {
    let system = if kotlin {
        BuildSystem::GradleKotlin
    } else {
        BuildSystem::GradleGroovy
    };
    let mut project = read(system, false, text).project;
    project.props_file = file.resolve_relative("gradle.properties");
    project
        .locks
        .extend(file.resolve_relative("gradle.lockfile"));
    project
}

/// The plugin ids a `build.gradle` or `build.gradle.kts` applies to itself,
/// read with the same block walker as [`build`]: one line or many, Groovy or
/// Kotlin DSL, `plugins { ... }` or `apply plugin:`. A plugin declared
/// `apply false` is not applied.
pub(in crate::extractors) fn applied_plugins(text: &str) -> BTreeSet<String> {
    read(BuildSystem::GradleGroovy, false, text).applied
}

/// A `settings.gradle` or `settings.gradle.kts`: the projects it includes, its
/// repositories, and the Kotlin and Android plugin versions it sets.
pub(super) fn settings(file: &FileInput, kotlin: bool, text: &str) -> Links {
    let system = if kotlin {
        BuildSystem::GradleKotlin
    } else {
        BuildSystem::GradleGroovy
    };
    let reader = read(system, true, text);
    let build_in = |dir: &str| -> Option<FileKey> {
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        file.resolve_relative(&format!("{prefix}build.gradle"))
            .or_else(|| file.resolve_relative(&format!("{prefix}build.gradle.kts")))
    };
    let children = reader
        .included
        .iter()
        .filter_map(|path| {
            let dir = path.trim_start_matches(':').replace(':', "/");
            (!dir.is_empty()).then(|| build_in(&dir)).flatten()
        })
        .collect();
    Links {
        system,
        repos: reader.project.repos,
        root: build_in(""),
        children,
        scopes: Vec::new(),
        runtimes: reader.project.runtimes,
    }
}

/// A `gradle.properties` file: `key=value` lines.
pub(super) fn properties(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with(['#', '!']) {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            Some((key.trim().to_string(), value.trim().to_string()))
        })
        .collect()
}
