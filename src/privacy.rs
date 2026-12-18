//! The privacy layer: the only place an [`Ident`] can be created.
//!
//! Every path, name or other identifier in the Report has type [`Ident`].
//! Its field is private to this module, so an extractor cannot emit a raw
//! string where an identifier belongs. It must ask the `Context`
//! (`Context::ident`) for one, and the answer depends on the privacy level:
//!
//! - `hashed` (default): a truncated HMAC-SHA256 of the identifier, keyed by a
//!   random per-scan salt. The salt lives in memory only.
//! - `aggregate`: `None`. There are no identifiers, so an extractor can only
//!   emit distributions and totals. Code that builds a per-entity record needs
//!   the `Ident`, so it has nothing to build the record from.
//! - `plain`: the path relative to the scan root, as is.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use hmac::{Hmac, KeyInit, Mac};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

/// Hex characters kept from the HMAC (64 bits).
const HASH_HEX_LEN: usize = 16;
const SALT_LEN: usize = 32;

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
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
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
}

/// Maps identifiers to the form the privacy level allows. Held by `Context`.
pub struct Identifiers {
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
    pub(crate) fn new(privacy: Privacy) -> Self {
        Self {
            level: privacy.level,
            key: privacy.salt,
        }
    }

    pub fn level(&self) -> PrivacyLevel {
        self.level
    }

    /// Identifier for `path`, relative to whichever of `roots` contains it.
    /// `None` in `aggregate`, or when `path` is outside every root.
    pub fn ident(&self, roots: &[PathBuf], path: &Path) -> Option<Ident> {
        let rel = roots.iter().find_map(|root| path.strip_prefix(root).ok())?;
        self.mint(&normalize(rel))
    }

    /// Identifier for the scan root at `index`: the root's directory name in `plain`.
    pub fn root_ident(&self, roots: &[PathBuf], index: usize) -> Option<Ident> {
        let root = roots.get(index)?;
        let canonical = root.canonicalize().unwrap_or_else(|_| root.clone());
        let name = canonical.file_name()?.to_string_lossy().into_owned();
        match self.level {
            PrivacyLevel::Aggregate => None,
            // The index keeps same-named roots apart; the absolute path stays
            // out so the id does not depend on where the scan ran.
            PrivacyLevel::Hashed => self.mint(&format!("root:{index}:{name}")),
            PrivacyLevel::Plain => Some(Ident(name)),
        }
    }

    fn mint(&self, text: &str) -> Option<Ident> {
        match self.level {
            PrivacyLevel::Aggregate => None,
            PrivacyLevel::Plain => Some(Ident(text.to_string())),
            PrivacyLevel::Hashed => {
                let mut mac =
                    Hmac::<Sha256>::new_from_slice(&self.key).expect("HMAC takes any key length");
                mac.update(text.as_bytes());
                let digest = mac.finalize().into_bytes();
                let mut hex = String::with_capacity(HASH_HEX_LEN);
                for byte in digest.iter().take(HASH_HEX_LEN / 2) {
                    hex.push_str(&format!("{byte:02x}"));
                }
                Some(Ident(hex))
            }
        }
    }
}

/// Forward-slash path, so one file maps to one identifier on every OS.
fn normalize(rel: &Path) -> String {
    rel.components()
        .filter_map(|c| match c {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(level: PrivacyLevel, salt: &str) -> Identifiers {
        Identifiers::new(Privacy::new(level, true, Some(salt)).unwrap())
    }

    #[test]
    fn aggregate_mints_nothing() {
        let roots = vec![PathBuf::from("/r")];
        let i = ids(PrivacyLevel::Aggregate, "s");
        assert_eq!(i.ident(&roots, Path::new("/r/a.rs")), None);
        assert_eq!(i.root_ident(&roots, 0), None);
    }

    #[test]
    fn hashed_is_stable_per_salt_and_differs_across_salts() {
        let roots = vec![PathBuf::from("/r")];
        let a = ids(PrivacyLevel::Hashed, "one").ident(&roots, Path::new("/r/x/a.rs"));
        let b = ids(PrivacyLevel::Hashed, "one").ident(&roots, Path::new("/r/x/a.rs"));
        let c = ids(PrivacyLevel::Hashed, "two").ident(&roots, Path::new("/r/x/a.rs"));
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.unwrap().as_str().len(), HASH_HEX_LEN);
    }

    #[test]
    fn plain_is_relative_to_the_root() {
        let roots = vec![PathBuf::from("/r")];
        let i = ids(PrivacyLevel::Plain, "s");
        assert_eq!(
            i.ident(&roots, Path::new("/r/x/a.rs")).unwrap().as_str(),
            "x/a.rs"
        );
        assert_eq!(i.ident(&roots, Path::new("/elsewhere/a.rs")), None);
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
