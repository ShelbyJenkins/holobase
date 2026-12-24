//! Holobase - Logical layer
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
pub mod database;
#[doc(hidden)]
pub mod native;
#[doc(hidden)]
pub mod orderable;
#[doc(hidden)]
pub mod redb;
#[doc(hidden)]
pub mod rkyv;
#[doc(hidden)]
pub mod sealed;
#[doc(hidden)]
pub mod storable;
#[doc(hidden)]
pub mod table;

use super::*;

// Visible to this crate's own modules, which reach each other through
// `use super::*`. None of these globs is `pub`.
pub(crate) use orderable::*;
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
pub use database::{Database, DatabaseErr, ReadTransaction, Transaction, WriteTransaction};
pub use table::{
    Index, IndexReader, IndexSpec, IndexedRecordTable, IndexedRecordWriter, MultimapIndex,
    MultimapIndexReader, MultimapValues, OwnedRow, QueryErr, RecordReader, RecordRow, RecordTable,
    RecordWriter, TableErr, TableSpec, UnindexedRecordTable,
};

// ------------------------------------------------------------------------- //
// Macro surface
// ------------------------------------------------------------------------- //
//
// Reachable so `#[holobase]` can expand into it, hidden so it is not offered.
// A hand-written impl of anything here is refused by [`Sealed`].

#[doc(hidden)]
pub mod __private {
    pub use super::{
        orderable::assert_ordered,
        rkyv::{
            KeyPart, RkyvAdmitted, assert_archived_size_sum, assert_storable, cmp_field_at,
            cmp_key_field_at, to_bytes,
        },
        sealed::Sealed,
        table::{IndexSchemaIdentity, IndexWriter, ReaderInWrite},
    };
    pub use crate::identity::{Ident, IdentErr};
    pub use crate::schema::__private::*;
}

/// Which leg of the round-trip a serialization error occurred on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecPhase {
    Bytes,
    View,
    ToOwned,
    Compare,
}

impl core::fmt::Display for CodecPhase {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            CodecPhase::Bytes => "bytes",
            CodecPhase::View => "view",
            CodecPhase::ToOwned => "to_owned",
            CodecPhase::Compare => "compare",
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

    /// Leaves a comparison that met a damaged key. redb lets a comparison return
    /// only an order, so [`catch`](Self::catch) returns the error.
    #[doc(hidden)]
    #[cold]
    pub fn raise(message: impl core::fmt::Display) -> ! {
        let error = Self::new(CodecPhase::Compare, message.to_string());
        // Nothing can return it here, so it prints its message instead.
        if cfg!(panic = "abort") {
            panic!("{error}");
        }

        std::panic::resume_unwind(Box::new(error))
    }

    /// Makes a call to redb. Returns an error if a comparison raised one, or if redb
    /// itself panicked, as it can on a damaged page.
    pub(crate) fn catch<R>(call: impl FnOnce() -> R) -> Result<R, Self> {
        std::panic::catch_unwind(core::panic::AssertUnwindSafe(call)).map_err(Self::from_panic)
    }

    pub(crate) fn from_panic(panic: Box<dyn core::any::Any + Send>) -> Self {
        match panic.downcast::<Self>() {
            Ok(error) => *error,
            Err(_) => Self::new(CodecPhase::Compare, "redb panicked".to_owned()),
        }
    }
}
