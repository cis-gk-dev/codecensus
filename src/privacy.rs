//! Public face of the privacy layer. The implementation, and the only code
//! that can mint an `Ident`, is private to the engine.

pub use crate::engine::privacy::{Ident, PlainNotConfirmed, Privacy, PrivacyLevel};
