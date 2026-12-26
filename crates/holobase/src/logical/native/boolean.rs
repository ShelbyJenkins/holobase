//! Holobase - Native boolean logical type
//! ========================================
//!
//! Implements storage and ordering for boolean values.
//!
//! One byte, and only two of its patterns are a value. `view` rejects the rest
//! instead of treating nonzero as true, so a column cannot drift into a third
//! state that compares as neither.
//!
//! `false` orders before `true`, matching `Ord` for `bool`.

use super::*;

impl Sealed for bool {}

impl Storable for bool {
    const SCHEMA: &'static Schema = &Schema::Leaf("bool");
    const FIXED_WIDTH: Option<usize> = Some(1);
    type Input = bool;
    type Owned = bool;
    type View<'a> = bool;
    type Bytes<'a> = [u8; 1];
    type FieldView<'a> = bool;

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok([u8::from(*value)])
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        match bytes {
            [0] => false,
            [1] => true,
            _ => Damaged::panic("invalid bool"),
        }
    }

    fn to_owned(view: Self::View<'_>) -> Self::Owned {
        view
    }

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
        *field
    }
}

impl RkyvAdmitted for bool {
    const STRUCTURE_CHECK: () = ();
}

impl Orderable for bool {
    #[inline]
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        Self::view(left).cmp(&Self::view(right))
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        left.cmp(right)
    }

    #[inline(always)]
    fn cmp_key_part(
        left: &StoredPart<'_, ::rkyv::Archived<Self>>,
        right: &StoredPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        Self::cmp_key(left.bytes(), right.bytes())
    }
}

const _: () = assert_storable::<bool>();
