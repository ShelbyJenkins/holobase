//! Holotype - Native nonzero numeric logical types
//! ========================================
//!
//! Implements storage and ordering for nonzero integer types.
//!
//! Stored exactly as the primitive inside, so the width and the ordering come
//! from [`number`](super::number). What is not shared is reading: `view`
//! rejects a zero, because zero is not a value of this type and handing one
//! back would be constructing an invalid one.
//!
//! That check makes the nonzero form worth using as a column rather than a
//! convenience at the edges. A column typed `NonZeroU64` cannot hold a zero
//! even if something writes bytes that say it does.

use super::*;
use core::num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16, NonZeroU32,
    NonZeroU64, NonZeroU128,
};

macro_rules! native_nonzero {
    (@archived_compare $left:ident, $right:ident, direct) => {
        $left.cmp($right)
    };
    (@archived_compare $left:ident, $right:ident, to_native) => {
        $left.to_native().cmp(&$right.to_native())
    };
    ($((
        $nonzero:ident,
        $primitive:ident,
        $token:ty,
        $archived_compare:ident
    )),* $(,)?) => {
        $(
            impl Sealed for $nonzero {}

            impl Storable for $nonzero {
                const SCHEMA: &'static Schema =
                    &Schema::Leaf(<$token as ::tstr::IsTStr>::STR);
                type Input = $nonzero;
                type Owned = $nonzero;
                type View<'a> = $nonzero;
                type Bytes<'a> = [u8; ::core::mem::size_of::<$primitive>()];

                fn as_input(&self) -> &Self::Input {
                    self
                }

                fn fixed_width() -> Option<usize> {
                    Some(::core::mem::size_of::<$primitive>())
                }

                fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
                    Ok(value.get().to_le_bytes())
                }

                fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
                    let array: Self::Bytes<'_> = bytes.try_into().map_err(|_| {
                        CodecErr::new(
                            CodecPhase::View,
                            format!(
                                "expected {} bytes, got {}",
                                ::core::mem::size_of::<$primitive>(),
                                bytes.len(),
                            ),
                        )
                    })?;
                    let value = <$primitive>::from_le_bytes(array);

                    <$nonzero>::new(value).ok_or_else(|| {
                        CodecErr::new(
                            CodecPhase::View,
                            concat!(
                                "expected a non-zero ",
                                stringify!($primitive),
                                " value",
                            )
                            .to_owned(),
                        )
                    })
                }

                fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
                    Ok(view)
                }
            }

            unsafe impl RkyvAdmitted for $nonzero {
                const STRUCTURE_CHECK: () = ();
            }

            impl Orderable for $nonzero {
                const ORDER_CHECK: () = ();

                fn cmp_view(
                    left: &Self::View<'_>,
                    right: &Self::View<'_>,
                ) -> ::core::cmp::Ordering {
                    left.get().cmp(&right.get())
                }

                fn cmp_archived(
                    left: &::rkyv::Archived<Self>,
                    right: &::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    native_nonzero!(@archived_compare left, right, $archived_compare)
                }

                #[inline(always)]
                fn cmp_key_part(
                    left: &KeyPart<'_, ::rkyv::Archived<Self>>,
                    right: &KeyPart<'_, ::rkyv::Archived<Self>>,
                ) -> ::core::cmp::Ordering {
                    <$primitive>::cmp_key(left.bytes(), right.bytes())
                }
            }

            const _: () = assert_storable::<$nonzero>();
        )*
    };
}

native_nonzero!(
    (NonZeroU8, u8, TS!(nonzero_u8), direct),
    (NonZeroU16, u16, TS!(nonzero_u16), to_native),
    (NonZeroU32, u32, TS!(nonzero_u32), to_native),
    (NonZeroU64, u64, TS!(nonzero_u64), to_native),
    (NonZeroU128, u128, TS!(nonzero_u128), to_native),
    (NonZeroI8, i8, TS!(nonzero_i8), direct),
    (NonZeroI16, i16, TS!(nonzero_i16), to_native),
    (NonZeroI32, i32, TS!(nonzero_i32), to_native),
    (NonZeroI64, i64, TS!(nonzero_i64), to_native),
    (NonZeroI128, i128, TS!(nonzero_i128), to_native),
);
