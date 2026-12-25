//! Holobase - Root and archived comparison
//! =========================================
//!
//! Defines the comparison contract for the types redb orders: ordinary-table
//! keys, multimap keys, and multimap members. [`storable`](super::storable)
//! owns storage, and a stored type that is never compared implements only that.
//!
//! Comparison is a separate contract because it is a separate capability. redb
//! reads comparison equality as identity, so a comparator that cannot separate
//! two distinct values makes them one entry. A type with nothing to compare has
//! no comparator to write here, which is what keeps it out of the positions
//! that would collapse it.

use super::{__private::KeyPart, *};

/// How one root is compared, standalone and inside an archive.
///
/// Comparison must separate distinct values and agree for stored bytes and
/// archived values. Records compare all fields in declaration order. A record
/// with no fields can still be stored as a value.
///
/// Native roots implement this in [`native`](super::native). Each one either
/// compares its whole value or, like `()` and `PhantomData`, has a single
/// logical value. A container implements it only when its elements do, because
/// its comparator is written in terms of theirs.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no order",
    label = "this type cannot be compared, so it cannot go here",
    note = "keys, index keys, and multimap members must implement `Orderable`"
)]
pub trait Orderable: Storable {
    /// Checks the ordering requirements of the type's fields or elements.
    #[doc(hidden)]
    const ORDER_CHECK: ();

    /// Compares two stored keys.
    ///
    /// Comparison runs once per node visited, for every lookup, insert, removal
    /// and range step, so anything done here is paid per comparison rather than
    /// per operation. A validating read is affordable per operation and is not
    /// affordable here: for a root whose validation walks its whole archived
    /// graph, every comparison re-checks fields the comparator never reads.
    ///
    /// The default keeps the validating read. A record or enum overrides this to
    /// check only what the comparison reads. A malformed key leaves it through
    /// `CodecErr::raise`, because redb gives a comparison no way to return an error.
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        Self::cmp_view(&Self::view_or_raise(left), &Self::view_or_raise(right))
    }

    /// Decodes a stored key inside a comparison.
    #[doc(hidden)]
    fn view_or_raise(key: &[u8]) -> Self::View<'_> {
        Self::view(key).unwrap_or_else(|error| CodecErr::raise(error.message))
    }

    /// Compares two decoded standalone roots.
    ///
    /// The comparison must be deterministic, total, antisymmetric, and
    /// transitive. Root and archived comparison must agree.
    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering;

    /// Compares two archived occurrences of this type.
    ///
    /// `Equal` means logical comparison equality, not archived-byte equality.
    #[doc(hidden)]
    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering;

    /// Compares two archived occurrences that nothing has checked yet.
    ///
    /// The default checks each one whole. An override checks everything it reads
    /// and orders like [`cmp_archived`](Self::cmp_archived).
    #[doc(hidden)]
    fn cmp_key_part(
        left: &KeyPart<'_, ::rkyv::Archived<Self>>,
        right: &KeyPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        Self::cmp_archived(left.check(), right.check())
    }
}

/// Checks the ordering proof required of a key, index key, or multimap member.
pub const fn assert_ordered<T: Orderable>() {
    const {
        let () = <T as Orderable>::ORDER_CHECK;
    }
}
