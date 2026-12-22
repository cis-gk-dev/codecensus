//! The privacy layer: the only place an [`Ident`] can be created.
//!
//! Every path, name or other identifier in the Report has type [`Ident`].
//! Its field is private to this module, so nothing else can emit a raw string
//! where an identifier belongs. The answer depends on the privacy level:
//!
//! - `hashed` (default): a truncated HMAC-SHA256 of the identifier, keyed by a
//!   random per-scan salt. The salt lives in memory only.
//! - `aggregate`: `None`. There are no identifiers, so an extractor can only
//!   emit distributions and totals. Code that builds a per-entity record needs
//!   the `Ident`, so it has nothing to build the record from.
//! - `plain`: the path relative to the scan root, as is.
//!
//! This module sits inside the private `engine` module. `Identifiers`, the only
//! thing that mints, can be built only by the engine, and extractors never see
//! it: they receive finished `Ident`s inside their per-file input.

use std::fmt;

use hmac::{Hmac, KeyInit, Mac};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use super::vocab::{EntityKind, ScanEntityKind};

/// Hex characters kept from the HMAC (64 bits).
const HASH_HEX_LEN: usize = 16;
const SALT_LEN: usize = 32;

/// How identifiers (file paths, type and function names, dependency names)
/// appear in the Report. Chosen with `--privacy`; recorded in `meta.privacy`.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum PrivacyLevel {
    /// Distributions and totals only; no identifiers at all.
    Aggregate,
    /// Identifiers are salted HMAC-SHA256 hashes. The default.
    #[default]
    Hashed,
    /// Real paths relative to the scan root and real names.
    Plain,
}

/// An identifier as it appears in the Report. Only this module can create one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, JsonSchema)]
#[serde(transparent)]
#[schemars(
    transparent,
    description = "An identifier: a salted hash (hashed) or a path relative to the scan root (plain)."
)]
pub struct Ident(String);

impl Ident {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A validated privacy choice. `plain` cannot be built without confirmation.
///
/// It is configuration only. It cannot mint an [`Ident`], so holding one gives
/// code outside the engine no way to produce identifiers.
pub struct Privacy {
    level: PrivacyLevel,
    salt: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PlainNotConfirmed;

impl fmt::Display for PlainNotConfirmed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "privacy level `plain` writes real file paths and names into the Report; \
             pass --confirm-plain as well to allow it, or use `hashed` (default) or `aggregate`"
        )
    }
}

impl std::error::Error for PlainNotConfirmed {}

impl Privacy {
    /// `fixed_salt` is for tests only. Without it, the salt is 32 random bytes
    /// from the OS, used for this scan and never written anywhere.
    pub fn new(
        level: PrivacyLevel,
        confirm_plain: bool,
        fixed_salt: Option<&str>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        if level == PrivacyLevel::Plain && !confirm_plain {
            return Err(Box::new(PlainNotConfirmed));
        }
        let salt = match fixed_salt {
            Some(text) => text.as_bytes().to_vec(),
            None => {
                let mut salt = vec![0u8; SALT_LEN];
                getrandom::fill(&mut salt).map_err(|e| format!("no OS randomness: {e}"))?;
                salt
            }
        };
        Ok(Self { level, salt })
    }

    pub fn level(&self) -> PrivacyLevel {
        self.level
    }
}

/// Maps identifiers to the form the privacy level allows. Engine-only.
pub(in crate::engine) struct Identifiers {
    level: PrivacyLevel,
    key: Vec<u8>,
}

impl fmt::Debug for Identifiers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Identifiers")
            .field("level", &self.level)
            .field("key", &"<redacted>")
            .finish()
    }
}

impl Identifiers {
    pub(in crate::engine) fn new(privacy: Privacy) -> Self {
        Self {
            level: privacy.level,
            key: privacy.salt,
        }
    }

    pub(in crate::engine) fn level(&self) -> PrivacyLevel {
        self.level
    }

    /// Identifier for the file at `rel` (forward-slash, relative to its root)
    /// under the root at `root_index`. `None` in `aggregate`. The root index
    /// keeps the same relative path in two roots apart.
    pub(in crate::engine) fn file(&self, root_index: usize, rel: &str) -> Option<Ident> {
        match self.level {
            PrivacyLevel::Aggregate => None,
            PrivacyLevel::Plain => Some(Ident(rel.to_string())),
            PrivacyLevel::Hashed => Some(self.hash(&format!("file:{root_index}:{rel}"))),
        }
    }

    /// Identifier for a directory under a root. `None` in `aggregate`.
    pub(in crate::engine) fn directory(&self, root_index: usize, rel: &str) -> Option<Ident> {
        match self.level {
            PrivacyLevel::Aggregate => None,
            PrivacyLevel::Plain => Some(Ident(rel.to_string())),
            PrivacyLevel::Hashed => Some(self.hash(&format!("directory:{root_index}:{rel}"))),
        }
    }

    /// Identifier for a scan root: its directory name in `plain`. The index
    /// keeps same-named roots apart; the absolute path stays out so the id
    /// does not depend on where the scan ran.
    pub(in crate::engine) fn root(&self, index: usize, name: &str) -> Option<Ident> {
        match self.level {
            PrivacyLevel::Aggregate => None,
            PrivacyLevel::Plain => Some(Ident(name.to_string())),
            PrivacyLevel::Hashed => Some(self.hash(&format!("root:{index}:{name}"))),
        }
    }

    /// Identifier for an entity (a type or function) inside the file at `rel`
    /// under `root_index`. `local_name` is the name qualified within the file
    /// (`Outer.Inner.method(int)`). `None` in `aggregate`. Salted like file
    /// identifiers, so in `hashed` the name never appears in the Report; in
    /// `plain` it reads `rel#kind:local_name`.
    pub(in crate::engine) fn entity(
        &self,
        root_index: usize,
        rel: &str,
        kind: EntityKind,
        local_name: &str,
    ) -> Option<Ident> {
        let tag = kind.tag();
        match self.level {
            PrivacyLevel::Aggregate => None,
            PrivacyLevel::Plain => Some(Ident(format!("{rel}#{tag}:{local_name}"))),
            PrivacyLevel::Hashed => {
                Some(self.hash(&format!("entity:{root_index}:{rel}:{tag}:{local_name}")))
            }
        }
    }

    /// Identifier for a scan-wide entity: one that belongs to no single file,
    /// so it carries no root or path. `name` is whatever the extractor uses to
    /// tell two such entities apart (a package name, prefixed by its language
    /// when languages could share names). `None` in `aggregate`. In `hashed`
    /// the name is salted into the hash and never appears in the Report; in
    /// `plain` it reads `kind:name`.
    pub(in crate::engine) fn scan_entity(&self, kind: ScanEntityKind, name: &str) -> Option<Ident> {
        let tag = kind.tag();
        match self.level {
            PrivacyLevel::Aggregate => None,
            PrivacyLevel::Plain => Some(Ident(format!("{tag}:{name}"))),
            PrivacyLevel::Hashed => Some(self.hash(&format!("scan:{tag}:{name}"))),
        }
    }

    /// Identifier for a commit author, keyed by the lowercased email (or the
    /// name when there is none). A salted hash in `hashed` and also in `plain`:
    /// an author name or email is never written at any level. `None` in
    /// `aggregate`.
    pub(in crate::engine) fn author(&self, key: &[u8]) -> Option<Ident> {
        match self.level {
            PrivacyLevel::Aggregate => None,
            PrivacyLevel::Plain | PrivacyLevel::Hashed => {
                Some(self.hash(&format!("author:{}", String::from_utf8_lossy(key))))
            }
        }
    }

    /// Identifier for a commit id. In `plain` the id is written as is, in
    /// `hashed` it is salted like other identifiers, and in `aggregate` there
    /// is no identifier. A commit id is not personal data, but it does
    /// identify a tree, so the default level hides it like any other.
    pub(in crate::engine) fn commit(&self, id: &str) -> Option<Ident> {
        match self.level {
            PrivacyLevel::Aggregate => None,
            PrivacyLevel::Plain => Some(Ident(id.to_string())),
            PrivacyLevel::Hashed => Some(self.hash(&format!("commit:{id}"))),
        }
    }

    fn hash(&self, text: &str) -> Ident {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.key).expect("HMAC takes any key length");
        mac.update(text.as_bytes());
        let digest = mac.finalize().into_bytes();
        let mut hex = String::with_capacity(HASH_HEX_LEN);
        for byte in digest.iter().take(HASH_HEX_LEN / 2) {
            hex.push_str(&format!("{byte:02x}"));
        }
        Ident(hex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(level: PrivacyLevel, salt: &str) -> Identifiers {
        Identifiers::new(Privacy::new(level, true, Some(salt)).unwrap())
    }

    #[test]
    fn aggregate_mints_nothing() {
        let i = ids(PrivacyLevel::Aggregate, "s");
        assert_eq!(i.file(0, "a.rs"), None);
        assert_eq!(i.root(0, "r"), None);
    }

    #[test]
    fn hashed_is_stable_per_salt_and_differs_across_salts() {
        let a = ids(PrivacyLevel::Hashed, "one").file(0, "x/a.rs");
        let b = ids(PrivacyLevel::Hashed, "one").file(0, "x/a.rs");
        let c = ids(PrivacyLevel::Hashed, "two").file(0, "x/a.rs");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.unwrap().as_str().len(), HASH_HEX_LEN);
    }

    #[test]
    fn same_relative_path_in_two_roots_gets_two_ids() {
        let i = ids(PrivacyLevel::Hashed, "s");
        assert_ne!(i.file(0, "a.rs"), i.file(1, "a.rs"));
    }

    #[test]
    fn plain_is_relative_to_the_root() {
        let i = ids(PrivacyLevel::Plain, "s");
        assert_eq!(i.file(0, "x/a.rs").unwrap().as_str(), "x/a.rs");
    }

    #[test]
    fn entity_ids_are_salted_and_keyed_by_file_kind_and_name() {
        let i = ids(PrivacyLevel::Hashed, "s");
        let a = i.entity(0, "A.java", EntityKind::Function, "A.run()");
        assert_eq!(a, i.entity(0, "A.java", EntityKind::Function, "A.run()"));
        assert_ne!(a, i.entity(0, "A.java", EntityKind::Type, "A.run()"));
        assert_ne!(a, i.entity(0, "B.java", EntityKind::Function, "A.run()"));
        assert_ne!(a, i.entity(1, "A.java", EntityKind::Function, "A.run()"));
        let other_salt = ids(PrivacyLevel::Hashed, "t");
        assert_ne!(
            a,
            other_salt.entity(0, "A.java", EntityKind::Function, "A.run()")
        );
        assert!(!a.unwrap().as_str().contains("run"));
        let aggregate = ids(PrivacyLevel::Aggregate, "s");
        assert_eq!(aggregate.entity(0, "A.java", EntityKind::Type, "A"), None);
        let plain = ids(PrivacyLevel::Plain, "s");
        assert_eq!(
            plain
                .entity(0, "src/A.java", EntityKind::Type, "A")
                .unwrap()
                .as_str(),
            "src/A.java#type:A"
        );
    }

    #[test]
    fn scan_entity_ids_are_salted_and_keyed_by_kind_and_name() {
        let i = ids(PrivacyLevel::Hashed, "s");
        let a = i.scan_entity(ScanEntityKind::Package, "java:com.acme");
        assert_eq!(a, i.scan_entity(ScanEntityKind::Package, "java:com.acme"));
        assert_ne!(a, i.scan_entity(ScanEntityKind::External, "java:com.acme"));
        assert_ne!(a, i.scan_entity(ScanEntityKind::Package, "java:com.other"));
        let other_salt = ids(PrivacyLevel::Hashed, "t");
        assert_ne!(
            a,
            other_salt.scan_entity(ScanEntityKind::Package, "java:com.acme")
        );
        assert!(!a.unwrap().as_str().contains("acme"));
        assert_eq!(
            ids(PrivacyLevel::Aggregate, "s").scan_entity(ScanEntityKind::Package, "p"),
            None
        );
        let plain = ids(PrivacyLevel::Plain, "s");
        assert_eq!(
            plain
                .scan_entity(ScanEntityKind::External, "java:java.util")
                .unwrap()
                .as_str(),
            "external:java:java.util"
        );
    }

    #[test]
    fn plain_needs_confirmation() {
        assert!(Privacy::new(PrivacyLevel::Plain, false, None).is_err());
        assert!(Privacy::new(PrivacyLevel::Hashed, false, None).is_ok());
    }

    #[test]
    fn debug_hides_the_salt() {
        let text = format!("{:?}", ids(PrivacyLevel::Hashed, "topsecret"));
        assert!(!text.contains("topsecret"));
    }
}
