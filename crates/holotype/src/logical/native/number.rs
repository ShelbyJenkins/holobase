//! Holotype - Native numeric logical types
//! ========================================
//!
//! Implements storage and ordering for primitive integer and floating-point types.
//!
//! Every one of these is fixed-width little-endian, which makes them the
//! elements a container frame can concatenate without storing anything about
//! where they begin and end.
//!
//! Little-endian is chosen for the archived form and kept here so the two agree
//! in size, unlike [`character`](super::character). It does mean byte order is
//! not numeric order, so comparison decodes both sides rather than comparing
//! bytes; a big-endian encoding would allow the memcmp but would disagree with
//! the archived form and cost every read a swap.
//!
//! Floats order by `total_cmp`, so `NaN` has a definite position rather than
//! making comparison partial. A partial order would break the tree: redb needs
//! every pair of keys to have an answer, and needs that answer to be the same
//! one every time.

use super::*;

macro_rules! native_scalar_storage {
    ($(($type:ty, $token:ty, $compare:expr, $archived_compare:expr)),* $(,)?) => {
        $(
            impl Sealed for $type {}

            impl Storable for $type {
                const SCHEMA: &'static Schema =
                    &Schema::Leaf(<$token as ::tstr::IsTStr>::STR);
                type Input = $type;
                type Owned = $type;
                type View<'a> = $type;
                type Bytes<'a> = [u8; ::core::mem::size_of::<$type>()];

                fn as_input(&self) -> &Self::Input {
                    self
                }

                fn fixed_width() -> Option<usize> {
                    Some(::core::mem::size_of::<$type>())
                }

                fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
                    Ok((*value).to_le_bytes())
                }

                #[inline]
                fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
                    let array: Self::Bytes<'_> = bytes.try_into().map_err(|_| {
                        CodecErr::new(
                            CodecPhase::View,
                            format!(
                                "expected {} bytes, got {}",
                                ::core::mem::size_of::<$type>(),
                                bytes.len(),
                            ),
                        )
                    })?;

                    Ok(<$type>::from_le_bytes(array))
                }

                fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
                    Ok(view)
                }
            }

            unsafe impl RkyvAdmitted for $type {
                const STRUCTURE_CHECK: () = ();
            }

            impl Orderable for $type {
                const ORDER_CHECK: () = ();

                #[inline]
                fn cmp_view(
                    left: &Self::View<'_>,
                    right: &Self::View<'_>,
                ) -> ::core::cmp::Ordering {
                    let compare: fn(&$type, &$type) -> ::core::cmp::Ordering = $compare;
                    compare(left, right)
                }

                fn cmp_archived(
                    left: &::rkyv::Archived<Self>,
                    right: &::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    let compare: fn(
                        &::rkyv::Archived<Self>,
                        &::rkyv::Archived<Self>,
                    ) -> ::core::cmp::Ordering = $archived_compare;
                    compare(left, right)
                }

                #[inline(always)]
                fn cmp_key_part(
                    left: &KeyPart<'_, ::rkyv::Archived<Self>>,
                    right: &KeyPart<'_, ::rkyv::Archived<Self>>,
                ) -> ::core::cmp::Ordering {
                    Self::cmp_key(left.bytes(), right.bytes())
                }
            }

            const _: () = assert_storable::<$type>();
        )*
    };
}

macro_rules! native_scalar {
    ($($type:ty => $token:ty),* $(,)?) => {
        native_scalar_storage!(
            $((
                $type,
                $token,
                |left: &$type, right: &$type| left.cmp(right),
                |left: &::rkyv::Archived<$type>, right: &::rkyv::Archived<$type>| {
                    left.cmp(right)
                }
            )),*
        );
    };
}

native_scalar!(
    u8 => TS!(u8),
    u16 => TS!(u16),
    u32 => TS!(u32),
    u64 => TS!(u64),
    u128 => TS!(u128),
    i8 => TS!(i8),
    i16 => TS!(i16),
    i32 => TS!(i32),
    i64 => TS!(i64),
    i128 => TS!(i128),
);

native_scalar_storage!(
    (
        f32,
        TS!(f32),
        |left: &f32, right: &f32| left.total_cmp(right),
        |left: &::rkyv::Archived<f32>, right: &::rkyv::Archived<f32>| {
            left.to_native().total_cmp(&right.to_native())
        }
    ),
    (
        f64,
        TS!(f64),
        |left: &f64, right: &f64| left.total_cmp(right),
        |left: &::rkyv::Archived<f64>, right: &::rkyv::Archived<f64>| {
            left.to_native().total_cmp(&right.to_native())
        }
    ),
);
