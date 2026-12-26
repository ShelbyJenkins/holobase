//! Holobase - Native unit logical type
//! ========================================
//!
//! Implements storage and ordering for the single unit value.
//!
//! Zero bytes, and every unit compares equal to every other. That is identity
//! rather than collapse: there is one value, so equality separating it from
//! nothing else loses nothing. A table keyed by unit holds one row because
//! there is one key, which makes it a usable singleton column rather than a
//! degenerate one.
//!
//! Being zero-width, unit cannot be a `Vec` element: no byte length could
//! record how many are there. Fixed-arity containers know their count from
//! their type, so `[(); 4]` and `((), ())` are fine.

use super::*;

impl Sealed for () {}

impl Storable for () {
    const SCHEMA: &'static Schema = &Schema::Leaf("unit");
    const FIXED_WIDTH: Option<usize> = Some(0);
    type Input = ();
    type Owned = ();
    type View<'a> = ();
    type Bytes<'a> = &'a [u8];
    type FieldView<'a> = ();

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(&[])
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        if !bytes.is_empty() {
            Damaged::panic("a unit has bytes");
        }
    }

    fn to_owned(_: Self::View<'_>) -> Self::Owned {}

    fn view_field(_: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {}
}

impl RkyvAdmitted for () {
    const STRUCTURE_CHECK: () = ();
}

// Unit compares `Equal` for every representation, but it has one logical value,
// so equality is still identity. A table keyed by unit holds one entry because
// there is one key to hold, not because distinct keys collapsed.
impl Orderable for () {
    #[inline]
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        Self::view(left);
        Self::view(right);
        core::cmp::Ordering::Equal
    }

    fn cmp_archived(
        _left: &::rkyv::Archived<Self>,
        _right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        core::cmp::Ordering::Equal
    }
}

const _: () = assert_storable::<()>();
