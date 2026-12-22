//! Closed vocabularies for Report keys and categories.
//!
//! Nothing here holds a string taken from the scanned tree. Every value is a
//! variant of an enum, a name from tokei's fixed language table, or an index
//! into a fixed extension list. Each type that carries a payload keeps it in a
//! private field, so only this module can build one. A Report map keyed by one
//! of these types therefore cannot carry a client identifier, in any privacy
//! level, through any safe public constructor.

use std::cmp::Ordering;

use schemars::{json_schema, JsonSchema, Schema, SchemaGenerator};
use serde::{Serialize, Serializer};
use tokei::LanguageType;

/// Text encoding detected for a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    ShiftJis,
    EucJp,
    Utf16Le,
    Utf16Be,
    /// No supported encoding decoded the bytes cleanly.
    Unknown,
}

/// Line terminator style of a text file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LineEnding {
    Lf,
    Crlf,
    Cr,
    /// More than one terminator style in one file.
    Mixed,
    /// The file has no line break.
    NoBreak,
}

/// Where a file's code comes from. Only `first_party` counts in main totals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    FirstParty,
    /// Written by a tool: header marker, generator file name or output directory.
    Generated,
    /// Third-party code committed into the tree: `node_modules`, `vendor`, bundles.
    Vendored,
}

/// Why a file was recorded but not read for content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    /// The content is not text. A file over the `--max-file-size` cap is
    /// `binary` when its first 8 KiB are.
    Binary,
    /// Text larger than the `--max-file-size` cap. Only its first 8 KiB are
    /// read, to tell it from a binary.
    Oversized,
    Minified,
    /// Symlinks are never followed.
    Symlink,
    /// A socket, device or other entry that is not a regular file.
    Special,
    /// Left out by `--include` / `--exclude`. Not read at all.
    Excluded,
    /// A file that a `.gitignore` inside the root, or the root repository's
    /// `.git/info/exclude`, matches and that the git index does not hold:
    /// build output, installed packages, local copies of the tree. It is not
    /// part of the repository. Listed and sized, not read at all.
    Gitignored,
    /// A file inside a directory that has its own `.git` and that the
    /// repository around it neither tracks nor names as a submodule: a clone
    /// of another project. Listed and sized, not read at all. Not a gap.
    NestedRepository,
}

/// Type of error that made a file fail. Messages are never recorded: they can
/// carry paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The file or directory entry could not be read.
    Io,
    /// An extractor could not parse the content.
    Parse,
    /// An extractor panicked or hit an internal error.
    Internal,
}

/// What kind of thing inside a file an entity identifier names. Part of the
/// identifier's input, so a type and a function with the same name get
/// different identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntityKind {
    Type,
    Function,
}

impl EntityKind {
    pub(in crate::engine) fn tag(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Function => "function",
        }
    }
}

/// What kind of scan-wide thing an identifier names: an entity that belongs to
/// no single file, such as a package that many files declare, or a dependency
/// target outside the scan. Part of the identifier's input, so a package and an
/// external target with the same name get different identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScanEntityKind {
    /// A package, namespace or module declared inside the scan.
    Package,
    /// A dependency target that is not declared inside the scan.
    External,
    /// A package coordinate (group and artifact) that is not named in clear.
    Coordinate,
    /// A clone bucket: the fingerprint of a window of normalized tokens that
    /// occurs in more than one place. The fingerprint is salted into the
    /// identifier, so it cannot be matched across scans or clients.
    Clone,
}

impl ScanEntityKind {
    pub(in crate::engine) fn tag(self) -> &'static str {
        match self {
            Self::Package => "package",
            Self::External => "external",
            Self::Coordinate => "coordinate",
            Self::Clone => "clone",
        }
    }
}

/// A language, as named by tokei's fixed table. Closed: only a `LanguageType`
/// converts into one.
///
/// ```compile_fail
/// // The payload is a private `LanguageType`, not a string.
/// let _ = codecensus::report::LanguageKey::from("acme");
/// ```
///
/// ```compile_fail
/// let _ = codecensus::report::LanguageKey("acme");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LanguageKey(LanguageType);

impl From<LanguageType> for LanguageKey {
    fn from(language: LanguageType) -> Self {
        Self(language)
    }
}

impl LanguageKey {
    pub fn name(self) -> &'static str {
        self.0.name()
    }

    /// The kind of the language, from the table in `language_kind.rs`.
    pub fn kind(self) -> LanguageKind {
        super::language_kind::kind_of(self.0)
    }
}

/// What a language is for, by GitHub Linguist's language types. `programming`
/// is code that runs, SQL and Razor or Blade views included; `markup` is HTML,
/// CSS, SVG, templating and typesetting; `data` is JSON, YAML, TOML, XML, INI
/// and other files that hold records or settings; `prose` is Markdown, plain text and other text written for
/// people. Tokei counts the text of `prose` files as comment lines and every
/// line of a `data` file as code, so only `programming` is a measure of code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LanguageKind {
    Programming,
    Markup,
    Data,
    Prose,
}

impl PartialOrd for LanguageKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for LanguageKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.name().cmp(other.name())
    }
}

impl Serialize for LanguageKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl JsonSchema for LanguageKey {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "LanguageKey".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let mut names: Vec<&str> = LanguageType::list()
            .iter()
            .map(|(language, _)| language.name())
            .collect();
        names.sort_unstable();
        names.dedup();
        json_schema!({
            "description": "A language name from tokei's fixed language table.",
            "type": "string",
            "enum": names,
        })
    }
}

/// A file extension, as far as it is safe to report. Extensions are facts, but
/// an arbitrary one (`.acme-billing`) can be a client identifier, so only
/// entries of [`WELL_KNOWN_EXTENSIONS`] appear as text. Anything else is
/// `<other>`, and a file with no extension is `<none>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
///
/// ```compile_fail
/// // A well-known extension is an index only this module can build, not a string.
/// let _ = codecensus::report::ExtensionToken::WellKnown("x");
/// ```
///
/// ```compile_fail
/// // Nor can an extractor build the payload type directly.
/// let _ = codecensus::report::KnownExtension(0);
/// ```
pub enum ExtensionToken {
    WellKnown(KnownExtension),
    Other,
    Missing,
}

impl ExtensionToken {
    pub(in crate::engine) fn from_file_name(name: &str) -> Self {
        let Some((stem, extension)) = name.rsplit_once('.') else {
            return Self::Missing;
        };
        if stem.is_empty() || extension.is_empty() {
            // `.gitignore`-style names and a trailing dot carry no extension.
            return Self::Missing;
        }
        let lower = extension.to_ascii_lowercase();
        match WELL_KNOWN_EXTENSIONS
            .iter()
            .position(|known| *known == lower)
        {
            Some(index) => Self::WellKnown(KnownExtension(index)),
            None => Self::Other,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::WellKnown(known) => known.as_str(),
            Self::Other => "<other>",
            Self::Missing => "<none>",
        }
    }
}

/// An index into [`WELL_KNOWN_EXTENSIONS`]. The field is private, so only this
/// module builds one. It orders by the extension text it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KnownExtension(usize);

impl KnownExtension {
    fn as_str(self) -> &'static str {
        WELL_KNOWN_EXTENSIONS[self.0]
    }
}

impl PartialOrd for KnownExtension {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for KnownExtension {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl Serialize for ExtensionToken {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl JsonSchema for ExtensionToken {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ExtensionToken".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let mut names: Vec<&str> = WELL_KNOWN_EXTENSIONS.to_vec();
        names.extend(["<other>", "<none>"]);
        names.sort_unstable();
        names.dedup();
        json_schema!({
            "description": "A well-known file extension, `<other>` for any other extension, or `<none>`.",
            "type": "string",
            "enum": names,
        })
    }
}

/// Extensions the Report may name. Lower case. Covers common binary, archive,
/// media, document and config types, the legacy artifacts of the target
/// stacks, and common source and data formats. Extend by adding to this list; a rename of an entry is a schema
/// change.
pub const WELL_KNOWN_EXTENSIONS: &[&str] = &[
    "7z",
    "a",
    "abap",
    "aspx",
    "asmx",
    "ashx",
    "ascx",
    "avi",
    "bak",
    "bas",
    "bin",
    "bmp",
    "bz2",
    "cbl",
    "cer",
    "cfg",
    "class",
    "cls",
    "cob",
    "conf",
    "cpy",
    "crt",
    "csproj",
    "dat",
    "db",
    "dfm",
    "dll",
    "doc",
    "docx",
    "dpr",
    "dtd",
    "dylib",
    "ear",
    "edmx",
    "eot",
    "exe",
    "flac",
    "fmb",
    "frm",
    "ftl",
    "gif",
    "gz",
    "hbm",
    "icns",
    "ico",
    "inc",
    "jar",
    "jcl",
    "jks",
    "jpeg",
    "jpg",
    "jspf",
    "jspx",
    "keystore",
    "lib",
    "lock",
    "log",
    "map",
    "master",
    "mdb",
    "mkv",
    "mov",
    "mp3",
    "mp4",
    "nupkg",
    "o",
    "obj",
    "odt",
    "ogg",
    "orig",
    "otf",
    "p12",
    "pco",
    "pdb",
    "pdf",
    "pem",
    "pfx",
    "phps",
    "phtml",
    "pli",
    "png",
    "ppt",
    "pptx",
    "properties",
    "psd",
    "pyc",
    "rar",
    "rej",
    "resx",
    "rpg",
    "rtf",
    "snk",
    "so",
    "sqlite",
    "sln",
    "swp",
    "tag",
    "tar",
    "tgz",
    "tif",
    "tiff",
    "tld",
    "tmp",
    "tpl",
    "ttf",
    "vbproj",
    "vm",
    "wav",
    "war",
    "webm",
    "webp",
    "whl",
    "woff",
    "woff2",
    "wsdl",
    "xls",
    "xlsx",
    "xsd",
    "xsl",
    "xslt",
    "xz",
    "zip",
    // Source, markup, text and data formats, for files the scan could not read.
    "bat",
    "c",
    "cc",
    "cjs",
    "cpp",
    "cs",
    "cshtml",
    "css",
    "csv",
    "cts",
    "dart",
    "dwg",
    "dxf",
    "ex",
    "go",
    "graphql",
    "groovy",
    "h",
    "hpp",
    "htm",
    "html",
    "ipynb",
    "java",
    "js",
    "json",
    "jsonl",
    "jsp",
    "jsx",
    "jww",
    "kt",
    "kts",
    "less",
    "lua",
    "m",
    "md",
    "mjs",
    "mm",
    "mts",
    "ndjson",
    "onnx",
    "parquet",
    "pas",
    "pbxproj",
    "php",
    "pl",
    "plist",
    "proto",
    "ps1",
    "pt",
    "py",
    "r",
    "razor",
    "rb",
    "rs",
    "safetensors",
    "sass",
    "scala",
    "scss",
    "sfc",
    "sh",
    "sql",
    "svelte",
    "svg",
    "swift",
    "tf",
    "toml",
    "ts",
    "tsv",
    "tsx",
    "txt",
    "vb",
    "vbs",
    "vue",
    "wasm",
    "xml",
    "yaml",
    "yml",
    // Files of a trade: drawings, maps, scans, sound and shapes.
    "3dm",
    "3ds",
    "3mf",
    "aac",
    "aif",
    "aiff",
    "amr",
    "blend",
    "catpart",
    "dae",
    "dcm",
    "dgn",
    "dicom",
    "fbx",
    "geojson",
    "glb",
    "gltf",
    "gpkg",
    "ifc",
    "iges",
    "igs",
    "jwc",
    "kml",
    "kmz",
    "m4a",
    "mbtiles",
    "mha",
    "mid",
    "midi",
    "nii",
    "nrrd",
    "opus",
    "osm",
    "p21",
    "ply",
    "po",
    "pro",
    "rvt",
    "shp",
    "skp",
    "sldasm",
    "sldprt",
    "step",
    "stl",
    "stp",
    "usd",
    "usda",
    "usdc",
    "usdz",
    "wma",
];
