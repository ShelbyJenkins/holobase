//! Holobase - Native character logical type
//! ========================================
//!
//! Implements storage and ordering for Unicode scalar values.
//!
//! Three bytes at the root, because a scalar value never exceeds `0x10FFFF`,
//! against four bytes archived, where rkyv keeps a `u32`. This is the type that
//! proves root and archived encodings are separate: a container's fixed width
//! is `T::FIXED_WIDTH * N` precisely because a frame holds root encodings,
//! and that product would be wrong by a byte per element if it were reasoning
//! about archived ones.
//!
//! `view` rejects surrogates and out-of-range values rather than handing back a
//! `char` that is not one.

use super::*;

impl Sealed for char {}

impl Storable for char {
    const SCHEMA: &'static Schema = &Schema::Leaf("char");
    const FIXED_WIDTH: Option<usize> = Some(3);
    type Input = char;
    type Owned = char;
    type View<'a> = char;
    type Bytes<'a> = [u8; 3];
    type FieldView<'a> = char;

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        let [first, second, third, _] = u32::from(*value).to_le_bytes();
        Ok([first, second, third])
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        let code = match *bytes {
            [first, second, third] => u32::from_le_bytes([first, second, third, 0]),
            _ => Damaged::panic("a char has the wrong length"),
        };

        char::from_u32(code).unwrap_or_else(|| Damaged::panic("invalid char"))
    }

    fn to_owned(view: Self::View<'_>) -> Self::Owned {
        view
    }

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
        field.to_native()
    }
}

impl RkyvAdmitted for char {
    const STRUCTURE_CHECK: () = ();
}

impl Orderable for char {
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
}

const _: () = assert_storable::<char>();
