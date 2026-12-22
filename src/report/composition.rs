//! Report types for what a tree is made of: lines by role and the code inside
//! component files.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;

use super::{LanguageKey, LanguageKind, LineCounts};

/// What a file is for, from its path alone. `test` is test code, helpers,
/// fixtures and mocks, by the file rule of the `tests` section and the common
/// test directories; `tooling` is build, check, release and CI scripts and
/// their configuration; `generated` is a file with the `generated` origin;
/// `content` is prose and SVG anywhere, and data files in content, docs and
/// locale directories; `product` is everything else, so a file the rules do
/// not know counts as `product`. In a scan root with no program outside its
/// `scripts` and `tools` directories, a program there is `product` and not
/// `tooling`; shell scripts stay `tooling`. The rules are in
/// `src/extractors/role.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CodeRole {
    Product,
    Test,
    Tooling,
    Generated,
    Content,
}

impl CodeRole {
    pub const ALL: [Self; 5] = [
        Self::Product,
        Self::Test,
        Self::Tooling,
        Self::Generated,
        Self::Content,
    ];
}

/// The trade a file format belongs to, from the extension: files that need
/// their own programs and knowledge to read. `cad` is drawings and building or
/// part models (`dwg`, `dxf`, `jww`, `sfc`, `step`, `ifc`, ...), `gis` is maps
/// (`shp`, `geojson`, `kml`, `gpkg`, ...), `medical_imaging` is scans (`dcm`,
/// `nii`, `nrrd`, ...), `audio` is sound (`wav`, `mp3`, `m4a`, `flac`, ...) and
/// `three_d` is meshes and scenes (`stl`, `gltf`, `fbx`, `obj` that is text,
/// ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DomainFormat {
    Cad,
    Gis,
    MedicalImaging,
    Audio,
    ThreeD,
}

impl DomainFormat {
    pub const ALL: [Self; 5] = [
        Self::Cad,
        Self::Gis,
        Self::MedicalImaging,
        Self::Audio,
        Self::ThreeD,
    ];
}

/// The languages that the content and the texts of the interface are written
/// in, from the places that hold one version per language. No name of a file or
/// folder is recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ContentLocales {
    /// Distinct locales: `en`, `ja`, `pt-BR` and `pt-PT` are four. Files that hold
    /// the default texts beside translated ones and name no language add one. 0
    /// when no place holds two versions, so content in one language is 0.
    pub locales: u64,
    /// Files of those locales.
    pub files: u64,
    /// Lines that are not blank in those files, by language without the region.
    /// `default` is the default texts of formats that name only the
    /// translations. A language outside the list is not recognized.
    pub lines: BTreeMap<ContentLanguage, u64>,
}

/// A language by its ISO 639-1 code, or `default` for texts whose place names no
/// language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContentLanguage {
    Ar,
    Bg,
    Bn,
    Ca,
    Cs,
    Da,
    De,
    El,
    En,
    Es,
    Et,
    Fa,
    Fi,
    Fr,
    He,
    Hi,
    Hr,
    Hu,
    Id,
    It,
    Ja,
    Ko,
    Lt,
    Lv,
    Ms,
    My,
    Nb,
    Ne,
    Nl,
    No,
    Pl,
    Pt,
    Ro,
    Ru,
    Sk,
    Sl,
    Sr,
    Sv,
    Ta,
    Te,
    Th,
    Tl,
    Tr,
    Uk,
    Ur,
    Vi,
    Zh,
    Default,
}

/// Line counts of the files with one role.
#[derive(Debug, Clone, Default, PartialEq, Serialize, JsonSchema)]
pub struct RoleLines {
    /// Every file of the role with a recognized language that was read.
    pub totals: LineCounts,
    /// The same lines split by the kind of language. `programming` is the
    /// measure of code.
    pub kinds: BTreeMap<LanguageKind, LineCounts>,
    /// The same lines split by language. A language embedded in a file adds
    /// lines and no file.
    pub languages: BTreeMap<LanguageKey, LineCounts>,
}

/// The code inside the component files of one format, and what of it no
/// extractor reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ComponentCode {
    /// Count of first-party component files that were read.
    pub files: u64,
    /// Of `files`, those with at least one script or expression that is read.
    pub files_with_code: u64,
    /// Count of script blocks that are read, Astro frontmatter included.
    /// External scripts, data blocks and unsupported languages are not.
    pub script_blocks: u64,
    /// Lines with code in those blocks. They count in `inventory.languages`
    /// under the language of the script, not under the component format.
    pub script_lines: u64,
    /// Count of markup expressions that are read. Only Astro's are.
    pub expressions: u64,
    /// Count of Astro expressions that are not read, because the TSX grammar
    /// rejects them.
    pub expressions_not_read: u64,
    /// Lines with code left in the markup. The directives and expressions of
    /// Vue and Svelte templates and of HTML attributes in them are not
    /// analyzed, and Astro's only as far as `expressions` says.
    pub markup_lines: u64,
}
