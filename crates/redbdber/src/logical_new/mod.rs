//! RedbDber - Logical layer
//! =========================
//!
//! Defines the logical schema, storage and comparison contracts, native-type
//! implementations, table access, and managed map/index contracts used to adapt
//! logical values to redb.

// pub mod native;
// pub mod old_linked_fields;
pub mod fields;
pub mod redb;
pub mod rkyv;
pub mod schema;
pub mod storable;

use super::*;

pub use fields::*;
// `self::` disambiguates these modules from the `redb` and `rkyv` crates.
pub use self::{redb::*, rkyv::*};
pub use schema::*;
pub use storable::*;

/// Which leg of the round-trip a serialization error occurred on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecPhase {
    Bytes,
    View,
    ToOwned,
}

impl core::fmt::Display for CodecPhase {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            CodecPhase::Bytes => "bytes",
            CodecPhase::View => "view",
            CodecPhase::ToOwned => "to_owned",
        })
    }
}

/// A (de)serialization failure for a stored value.
#[derive(Debug, thiserror::Error)]
#[error("storable codec failed during {phase}: {message}")]
pub struct CodecErr {
    pub phase: CodecPhase,
    pub message: String,
}

impl CodecErr {
    /// Creates a codec failure for one round-trip phase.
    pub fn new(phase: CodecPhase, message: String) -> Self {
        Self { phase, message }
    }
}
