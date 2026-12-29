//! Holobase - Root and archived comparison
//! =========================================
//!
//! The order of keys, index keys and multimap members. redb treats keys that
//! compare equal as one key, so different values must never compare equal.

use super::{__private::StoredPart, *};

/// The order of a type, which a key or an index key needs. Every [`Storable`] type has
/// one.
///
/// Fields and enum variants compare in declaration order.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no order",
    label = "this type cannot be compared, so it cannot go here",
    note = "keys, index keys, and multimap members must implement `Orderable`"
)]
pub trait Orderable: Storable {
    /// Compares two stored keys. redb calls this several times for each lookup and
    /// write, so it checks only the bytes that it reads.
    ///
    /// The order must be total, and the same as that of `cmp_archived`.
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering;

    /// Compares two values in rkyv's form, where equal values can have different bytes.
    #[doc(hidden)]
    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering;

    /// Like [`cmp_archived`](Self::cmp_archived), for parts of keys that nothing has
    /// checked yet. The default checks both parts as a whole. An override must check
    /// what it reads.
    #[doc(hidden)]
    fn cmp_key_part(
        left: &StoredPart<'_, ::rkyv::Archived<Self>>,
        right: &StoredPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        Self::cmp_archived(left.check(), right.check())
    }
}
