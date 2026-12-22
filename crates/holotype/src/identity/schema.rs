//! Holotype - Materialized schema identity
//! ========================================
//!
//! Binds a stored type to the schema id materialized for one concrete table
//! column.

use crate::logical::Storable;

/// Supplies the schema id redb uses for one stored column type.
///
/// The id is rendered where the complete stored type becomes concrete. This
/// separate provider lets generic storage adapters carry that rendered value
/// without asking the generic [`Storable`] implementation to allocate it.
#[doc(hidden)]
pub trait SchemaIdentity<S: Storable + ?Sized>: 'static {
    const REDB_TYPE_NAME: &'static str;
}
