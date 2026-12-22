//! Holotype - Native character logical type
//! ========================================
//!
//! Implements storage and ordering for Unicode scalar values.
//!
//! Three bytes at the root, because a scalar value never exceeds `0x10FFFF`,
//! against four bytes archived, where rkyv keeps a `u32`. This is the type that
//! proves root and archived encodings are separate: a container's fixed width
//! is `T::fixed_width() * N` precisely because a frame holds root encodings,
//! and that product would be wrong by a byte per element if it were reasoning
//! about archived ones.
//!
//! `view` rejects surrogates and out-of-range values rather than handing back a
//! `char` that is not one.

use super::*;

impl Sealed for char {}

impl Storable for char {
    const SCHEMA: &'static Schema = &Schema::Leaf("char");
    type Input = char;
    type Owned = char;
    type View<'a> = char;
    type Bytes<'a> = [u8; 3];

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn fixed_width() -> Option<usize> {
        Some(3)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        let [first, second, third, _] = u32::from(*value).to_le_bytes();
        Ok([first, second, third])
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        let array: [u8; 3] = bytes.try_into().map_err(|_| {
            CodecErr::new(
                CodecPhase::View,
                format!("expected 3 bytes, got {}", bytes.len()),
            )
        })?;
        let code = u32::from_le_bytes([array[0], array[1], array[2], 0]);

        char::from_u32(code).ok_or_else(|| {
            CodecErr::new(
                CodecPhase::View,
                format!("invalid Unicode scalar value: {code:#x}"),
            )
        })
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(view)
    }
}

unsafe impl RkyvAdmitted for char {
    const STRUCTURE_CHECK: () = ();
}

impl Orderable for char {
    const ORDER_CHECK: () = ();

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        left.cmp(right)
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        left.cmp(right)
    }
}

const _: () = assert_storable::<char>();
