//! Holobase - Logical layer
//! =========================
//!
//! Defines the logical schema, storage and comparison contracts, native-type
//! implementations, table access, and managed map/index contracts used to adapt
//! logical values to redb.

mod database;
#[doc(hidden)]
pub mod native;
#[doc(hidden)]
pub mod orderable;
#[doc(hidden)]
pub mod redb;
#[doc(hidden)]
pub mod rkyv;
mod sealed;
#[doc(hidden)]
pub mod storable;
mod table;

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
pub use database::{DatabaseErr, Transaction};
pub use table::{
    IndexReader, IndexedRecordWriter, MultimapIndexReader, MultimapValues, OwnedRow, QueryErr,
    RecordReader, RecordRow, RecordWriter, TableErr,
};

// ------------------------------------------------------------------------- //
// Macro surface
// ------------------------------------------------------------------------- //
//
// Macro expansions must be able to name these types in downstream crates.

#[doc(hidden)]
pub mod __private {
    pub use super::{
        database::{Database, ReadTransaction, WriteTransaction},
        orderable::assert_ordered,
        rkyv::{
            KeyPart, RkyvAdmitted, assert_archived_size_sum, assert_storable, cmp_field_at,
            cmp_key_field_at, to_bytes,
        },
        sealed::{PrivateField, Sealed},
        table::{
            Index, IndexSchemaIdentity, IndexSpec, IndexWriter, IndexedRecordTable, MultimapIndex,
            ReaderInWrite, RecordTable, TableSpec, UnindexedRecordTable,
        },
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
