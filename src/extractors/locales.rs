//! Which language a content or translation file is written in, by where it sits.
//!
//! A two-letter folder can be anything (`id`, `is`, `no`), so a code counts only
//! where one is expected, and only when the same place holds a second one.
//! Folder names are compared within the scan and dropped.

use std::collections::{BTreeMap, BTreeSet};

use super::role::role_of;
use crate::extract::FileInput;
use crate::report::{CodeRole, ContentLanguage as L, ContentLocales, Origin};

/// One text in one language.
pub(super) struct Text {
    /// What the versions of this text share: their folder, and their name when
    /// the code is a part of it.
    place: (usize, Vec<String>),
    language: L,
    /// The code with its region, in lower case. Empty for the default.
    locale: String,
    /// Where a folder or a name of this shape means a language and nothing else.
    certain: bool,
    lines: u64,
}

const LANGUAGES: &[(&str, L)] = &[
    ("ar", L::Ar),
    ("bg", L::Bg),
    ("bn", L::Bn),
    ("ca", L::Ca),
    ("cs", L::Cs),
    ("da", L::Da),
    ("de", L::De),
    ("el", L::El),
    ("en", L::En),
    ("es", L::Es),
    ("et", L::Et),
    ("fa", L::Fa),
    ("fi", L::Fi),
    ("fr", L::Fr),
    ("he", L::He),
    ("hi", L::Hi),
    ("hr", L::Hr),
    ("hu", L::Hu),
    ("id", L::Id),
    ("it", L::It),
    ("ja", L::Ja),
    ("ko", L::Ko),
    ("lt", L::Lt),
    ("lv", L::Lv),
    ("ms", L::Ms),
    ("my", L::My),
    ("nb", L::Nb),
    ("ne", L::Ne),
    ("nl", L::Nl),
    ("no", L::No),
    ("pl", L::Pl),
    ("pt", L::Pt),
    ("ro", L::Ro),
    ("ru", L::Ru),
    ("sk", L::Sk),
    ("sl", L::Sl),
    ("sr", L::Sr),
    ("sv", L::Sv),
    ("ta", L::Ta),
    ("te", L::Te),
    ("th", L::Th),
    ("tl", L::Tl),
    ("tr", L::Tr),
    ("uk", L::Uk),
    ("ur", L::Ur),
    ("vi", L::Vi),
    ("zh", L::Zh),
];

/// Directories that hold one file or folder per language.
const TRANSLATIONS: &[&str] = &[
    "_locales",
    "locales",
    "locale",
    "i18n",
    "l10n",
    "translations",
    "lang",
    "langs",
    "messages",
];

/// Codes that are also a word or an abbreviation in names: `pages/id`,
/// `docs/no`, `policy-hr.md`, `setup-cs.md`. Outside a directory for
/// translations they count beside another language only.
const WORDS: &[&str] = &[
    "bg", "ca", "cs", "da", "el", "et", "he", "hi", "hr", "id", "it", "lt", "ms", "my", "ne", "no",
    "pl", "sk", "sl", "sr", "ta", "te", "tl", "tr", "vi",
];

/// Directories that hold text for readers.
const CONTENT: &[&str] = &[
    "content",
    "contents",
    "docs",
    "doc",
    "documentation",
    "_posts",
    "posts",
    "pages",
];

/// `ja`, `pt-BR`, `zh_Hant` and Android's `zh-rCN`.
fn code(text: &str) -> Option<Code> {
    let (language, region) = match text.split_once(['-', '_']) {
        Some((language, region)) => (language, region),
        None => (text, ""),
    };
    let known = LANGUAGES.iter().find(|(code, _)| *code == language)?.1;
    let region = region.strip_prefix('r').unwrap_or(region);
    let plain = region.is_empty()
        || ((2..=4).contains(&region.len())
            && region.starts_with(|c: char| c.is_ascii_uppercase())
            && region.chars().all(|c| c.is_ascii_alphabetic()));
    plain.then(|| (known, format!("{language}{region}").to_ascii_lowercase()))
}

/// A language, and its code with the region in lower case.
type Code = (L, String);

/// Where the texts of one name differ by language.
struct Place {
    path: Vec<String>,
    /// None is the default one.
    code: Option<Code>,
    certain: bool,
}

/// The place and the language of a file.
fn place(file: &FileInput) -> Option<Place> {
    let dirs = file.dir_names();
    let below = |names: &[&str], end: usize| {
        dirs[..end]
            .iter()
            .any(|dir| names.contains(&dir.to_ascii_lowercase().as_str()))
    };
    for (at, dir) in dirs.iter().enumerate() {
        let native = dir
            .strip_suffix(".lproj")
            .or_else(|| dir.strip_prefix("values-"));
        let expected = native.is_some() || below(TRANSLATIONS, at) || below(CONTENT, at);
        if let Some(found) = code(native.unwrap_or(dir)).filter(|_| expected) {
            let mut place = dirs[..at].to_vec();
            if dir.starts_with("values-") {
                place.push("values".to_string());
            }
            return Some(Place {
                path: place,
                code: Some(found),
                certain: native.is_some() || below(TRANSLATIONS, at),
            });
        }
    }
    if file.has_name("strings.xml") && dirs.last().is_some_and(|dir| dir == "values") {
        return Some(Place {
            path: dirs.to_vec(),
            code: None,
            certain: true,
        });
    }
    let stem = file.file_stem();
    let translated = below(TRANSLATIONS, dirs.len());
    if let Some(found) = code(stem).filter(|_| translated) {
        return Some(Place {
            path: dirs.to_vec(),
            code: Some(found),
            certain: true,
        });
    }
    let any = |extensions: &[&str]| extensions.iter().any(|e| file.has_extension(e));
    let resource = any(&["arb", "properties", "resx", "xlf"]);
    let prose = any(&["md", "mdx"]) && below(CONTENT, dirs.len());
    if !(resource || prose || (translated && any(&["json", "yaml", "yml", "po"]))) {
        return None;
    }
    let mut place = dirs.to_vec();
    // `application-it.properties` is a profile of Spring: a bundle has a `_`.
    let separators: &[char] = if any(&["properties"]) {
        &['_']
    } else {
        &['.', '_', '-']
    };
    // The code is the last part of the name, and can hold a `_` of its own.
    let found = stem
        .match_indices(separators)
        .find_map(|(at, _)| Some((at, code(&stem[at + 1..])?)));
    place.push(stem[..found.as_ref().map_or(stem.len(), |(at, _)| *at)].to_string());
    Some(Place {
        path: place,
        code: found.map(|(_, code)| code),
        certain: resource || translated,
    })
}

pub(super) fn read(file: &FileInput) -> Option<Text> {
    if file.origin() != Origin::FirstParty || role_of(file) == CodeRole::Test {
        return None;
    }
    let text = file.text()?;
    let place = place(file)?;
    let (language, locale) = place.code.unwrap_or((L::Default, String::new()));
    Some(Text {
        place: (file.root_index(), place.path),
        language,
        locale,
        certain: place.certain,
        lines: text.lines().filter(|line| !line.trim().is_empty()).count() as u64,
    })
}

pub(super) fn count<'a>(texts: impl Iterator<Item = &'a Text> + Clone) -> ContentLocales {
    let mut places: BTreeMap<_, (BTreeSet<&str>, bool)> = BTreeMap::new();
    for text in texts.clone() {
        let (locales, certain) = places.entry(&text.place).or_default();
        locales.insert(&text.locale);
        *certain |= text.certain || !(text.locale.is_empty() || WORDS.contains(&&*text.locale));
    }
    let mut counted = ContentLocales::default();
    let mut locales = BTreeSet::new();
    for text in texts.filter(|text| {
        let (locales, certain) = &places[&text.place];
        locales.len() > 1 && *certain
    }) {
        locales.insert(&text.locale);
        counted.files += 1;
        *counted.lines.entry(text.language).or_default() += text.lines;
    }
    counted.locales = locales.len() as u64;
    counted
}
