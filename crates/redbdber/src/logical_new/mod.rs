//! RedbDber - Logical layer
//! =========================
//!
//! Defines the logical schema, storage and comparison contracts, native-type
//! implementations, table access, and managed map/index contracts used to adapt
//! logical values to redb.

pub mod native;
// pub mod old_linked_fields;
pub mod fields;
pub mod redb;
mod rkyv;
pub mod schema;
pub mod storable;
pub mod table;

#[doc(hidden)]
pub mod __private {
    pub use super::rkyv::{assert_archived_size_sum, assert_storable, cmp_field_at, RkyvAdmitted};
}

use super::*;

pub use self::redb::*;
pub use fields::*;
pub use schema::*;
pub use storable::*;
pub use table::*;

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
