//! RedbDber - Root and archived comparison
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
//!
//! This exists only because some values can be 'payload' only.

use super::*;

/// How one root is compared, standalone and inside an archive.
///
/// Implementing this is the claim that comparison separates distinct values. A
/// record that declares every field as payload compares `Equal` for every
/// stored representation, so a table keyed by it holds one entry no matter how
/// many distinct records are written to it. Such a record is still
/// [`Storable`]: an ordinary table's value is never compared, so a payload-only
/// record stands on its own as a value. It has no comparator, so it does not
/// implement this, and every ordered position bounds on this.
///
/// Native roots implement this in [`native`](super::native). Each one either
/// compares its whole value or, like `()` and `PhantomData`, has a single
/// logical value. A container implements it only when its elements do, because
/// its comparator is written in terms of theirs. `#[redbdber]` implements it
/// for a record with at least one compared field, and
/// [`FieldDesc::compared`](crate::schema::__private::FieldDesc::compared) admits only
/// ordered field types, so a compared field always contributes an order of its
/// own.
///
/// The trait is unsealed, like [`Storable`]. A manual implementation must keep
/// its two comparators consistent with each other and with its stored bytes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no order",
    label = "this type cannot be compared, so it cannot go here",
    note = "keys, index keys, and multimap members are ordered; a record whose fields are all `#[redbdber(payload)]` has nothing to compare and can only be a value"
)]
pub trait Orderable: Storable {
    /// Proves the claim this trait makes.
    ///
    /// Leaf roots have nothing to prove and use `()`. A record points this at
    /// [`FieldDesc::assert_any_compared`](super::fields::FieldDesc::assert_any_compared),
    /// which rejects a comparator with no field to read.
    #[doc(hidden)]
    const ORDER_CHECK: ();

    /// Reads a view for comparison alone.
    ///
    /// Comparison runs once per node visited, for every lookup, insert, removal
    /// and range step, so anything done here is paid per comparison rather than
    /// per operation. A validating read is affordable per operation and is not
    /// affordable here: for a root whose validation walks its whole archived
    /// graph, every comparison re-checks fields the comparator never reads,
    /// including payload fields that exist precisely to be skipped.
    ///
    /// The default keeps the validating read, so a type is no less safe than
    /// its [`Storable::view`]. A type overrides this only when its bytes are
    /// checked at the boundaries instead: [`Storable::bytes`] builds them from
    /// a live value, and every read a caller can reach goes through
    /// [`Storable::view`].
    ///
    /// # Safety
    ///
    /// `bytes` must be a complete encoding of `Self` produced by
    /// [`Storable::bytes`], unmodified since.
    ///
    /// An override may skip validation, which is the point of it, so bytes that
    /// would have failed validation are undefined behavior here rather than an
    /// error: a truncated buffer, a foreign encoding, or a corrupted page
    /// yields a reference built from whatever the bytes happen to say. The
    /// caller owes the guarantee that validation would otherwise have provided.
    ///
    /// An override that reads an archived root additionally relies on
    /// [`RkyvAdmitted`](crate::__private::RkyvAdmitted) having admitted every
    /// reachable type, since that is what establishes the alignment the
    /// unchecked read assumes.
    unsafe fn view_for_cmp(bytes: &[u8]) -> Self::View<'_> {
        Self::view_or_panic(bytes)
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
}

/// Checks the ordering proof required of a key, index key, or multimap member.
pub const fn assert_ordered<T: Orderable>() {
    const {
        let () = <T as Orderable>::ORDER_CHECK;
    }
}
