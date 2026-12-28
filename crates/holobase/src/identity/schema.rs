//! Holobase - Materialized schema identity
//! ========================================
//!
//! Hands the schema id of a column to redb.

use crate::logical::Storable;

/// The schema id of a column that stores an `S`. A generic type cannot render its own
/// id, so each table renders those of its columns.
#[doc(hidden)]
pub trait SchemaIdentity<S: Storable + ?Sized>: 'static {
    const REDB_TYPE_NAME: &'static str;
}
