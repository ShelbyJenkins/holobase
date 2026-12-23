//! Holotype - Native boolean logical type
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
    type Input = bool;
    type Owned = bool;
    type View<'a> = bool;
    type Bytes<'a> = [u8; 1];

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn fixed_width() -> Option<usize> {
        Some(1)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok([u8::from(*value)])
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        match bytes {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(CodecErr::new(
                CodecPhase::View,
                format!("invalid bool byte pattern: {bytes:?}"),
            )),
        }
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(view)
    }
}

unsafe impl RkyvAdmitted for bool {
    const STRUCTURE_CHECK: () = ();
}

impl Orderable for bool {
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

    #[inline(always)]
    fn cmp_key_part(
        left: &KeyPart<'_, ::rkyv::Archived<Self>>,
        right: &KeyPart<'_, ::rkyv::Archived<Self>>,
    ) -> core::cmp::Ordering {
        u8::cmp_key(left.bytes(), right.bytes())
    }
}

const _: () = assert_storable::<bool>();
