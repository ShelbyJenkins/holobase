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
// `use super::*`.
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
pub use database::{CloseErr, DatabaseBuilder, DatabaseErr, SharedOpenErr, Transaction};
pub use table::{
    IndexReader, IndexedRecordWriter, MultimapIndexReader, MultimapValues, OwnedRow, RecordReader,
    RecordRow, RecordWriter, TableErr,
};

// ------------------------------------------------------------------------- //
// Macro surface
// ------------------------------------------------------------------------- //
//
// Macro expansions must be able to name these types in downstream crates.

#[doc(hidden)]
pub mod __private {
    pub use super::{
        database::{Database, DatabaseId, ReadSnapshot, ReadTransaction, WriteTransaction},
        rkyv::{
            Damaged, RkyvAdmitted, StoredPart, assert_archived_size_sum, assert_storable,
            cmp_field_at, cmp_key_field_at, to_bytes,
        },
        sealed::{PrivateField, Sealed},
        table::{
            Index, IndexSchemaIdentity, IndexSpec, IndexWriter, IndexedRecordTable, MultimapIndex,
            ReaderInWrite, RecordTable, TableReference, TableSpec, UnindexedRecordTable,
        },
    };
    pub use crate::identity::{Ident, IdentErr};
    pub use crate::schema::__private::*;
}

/// A value that is too large to store.
#[derive(Debug, thiserror::Error)]
#[error("the value is too large to store")]
pub struct CodecErr;
