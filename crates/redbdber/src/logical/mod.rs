//! RedbDber - Logical layer
//! =========================
//!
//! Defines the logical schema, storage and comparison contracts, native-type
//! implementations, table access, and managed map/index contracts used to adapt
//! logical values to redb.

// Every module below is private. What leaves this layer is the two lists at the
// bottom: an API a caller drives tables through, and a `__private` surface the
// macros expand into. Nothing else has a path out, so a caller cannot reach an
// implementation detail even by naming its module.
//
// The modules stay `#[doc(hidden)] pub` rather than bare `mod` only so the doc
// links between them keep resolving. Nothing is re-exported from them directly.
#[doc(hidden)]
pub mod fields;
#[doc(hidden)]
pub mod native;
#[doc(hidden)]
pub mod orderable;
#[doc(hidden)]
pub mod redb;
#[doc(hidden)]
pub mod rkyv;
#[doc(hidden)]
pub mod schema;
#[doc(hidden)]
pub mod sealed;
#[doc(hidden)]
pub mod storable;
#[doc(hidden)]
pub mod table;

use super::*;

// Visible to this crate's own modules, which reach each other through
// `use super::*`. None of these globs is `pub`.
pub(crate) use fields::*;
pub(crate) use orderable::*;
pub(crate) use schema::*;
pub(crate) use sealed::Sealed;

// ------------------------------------------------------------------------- //
// Public API
// ------------------------------------------------------------------------- //
//
// What a caller needs to store records and query tables, and nothing else. The
// two storage traits appear because they are bounds a caller writes; neither
// can be implemented from outside.

pub use orderable::Orderable;
pub use storable::Storable;

pub use self::redb::{KeyAccess, StorableAccess};
pub use table::{
    Index, IndexReader, IndexSpec, IndexedRecordTable, MultimapIndex, MultimapIndexReader,
    MultimapValues, QueryErr, RecordReader, RecordTable, TableErr,
};

// ------------------------------------------------------------------------- //
// Macro surface
// ------------------------------------------------------------------------- //
//
// Reachable so `#[redbdber]` can expand into it, hidden so it is not offered.
// A hand-written impl of anything here is refused by [`Sealed`].

#[doc(hidden)]
pub mod __private {
    pub use super::{
        fields::{FieldDesc, FieldSchema, FieldValue, FieldsSchema},
        orderable::assert_ordered,
        rkyv::{RkyvAdmitted, assert_archived_size_sum, assert_storable, cmp_field_at},
        schema::{
            Array, Boxed, ElementDesc, Fields, Leaf, Newtype, Optional, SchemaId, Sequence, Tuple,
            TupleSchema, VariantDesc, VariantSchema, Variants, VariantsSchema,
        },
        sealed::Sealed,
    };
    pub use crate::identity::{Ident, IdentErr};
}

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
