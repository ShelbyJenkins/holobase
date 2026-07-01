use super::{CodecError, CodecPhase, KeyCodec, ValueCodec};
use std::cmp::Ordering;

/// Zero-copy codec backed by rkyv.
pub enum RkyvCodec {}

/// Opt-in: "this payload may be stored with rkyv." Deliberately minimal — the
/// heavy operational bounds live on the codec impls (a trait-level
/// `where Archived<Self>: …` would not propagate to use sites, since `Portable`
/// is sealed), so this stays a one-line impl for conforming types.
pub trait RkyvValue: ::rkyv::Archive + Sized + 'static {}

/// Opt-in for rkyv *keys*. Supplies [`RkyvKey::compare_archived`], which
/// defaults to deserialize-then-[`Ord`] but can be overridden to compare archived
/// data directly.
pub trait RkyvKey: RkyvAdmitted + ::rkyv::Archive + Sized + Ord
where
    ::rkyv::Archived<Self>:
        ::rkyv::Deserialize<Self, ::rkyv::api::high::HighDeserializer<::rkyv::rancor::Error>>,
{
    /// Default: deserialize both sides and compare via `Ord`. Override to order on archived fields
    /// without a full deserialize, e.g. `a.run_at_ms.cmp(&b.run_at_ms)`. Any override MUST agree
    /// with the logical `Ord` order.
    fn compare_archived(a: &::rkyv::Archived<Self>, b: &::rkyv::Archived<Self>) -> Ordering {
        let a: Self = ::rkyv::deserialize::<Self, ::rkyv::rancor::Error>(a)
            .expect("rkyv key deserialize (lhs)");
        let b: Self = ::rkyv::deserialize::<Self, ::rkyv::rancor::Error>(b)
            .expect("rkyv key deserialize (rhs)");
        a.cmp(&b)
    }
}

impl<T> ValueCodec<T> for RkyvCodec
where
    T: RkyvAdmitted
        + Sized
        + 'static
        + for<'a> ::rkyv::Serialize<
            ::rkyv::api::high::HighSerializer<
                ::rkyv::util::AlignedVec,
                ::rkyv::ser::allocator::ArenaHandle<'a>,
                ::rkyv::rancor::Error,
            >,
        >,
    ::rkyv::Archived<T>: Sized
        + ::rkyv::Portable
        + for<'a> ::rkyv::bytecheck::CheckBytes<
            ::rkyv::api::high::HighValidator<'a, ::rkyv::rancor::Error>,
        > + ::rkyv::Deserialize<T, ::rkyv::api::high::HighDeserializer<::rkyv::rancor::Error>>,
{
    type Owned = T;

    type View<'a>
        = &'a ::rkyv::Archived<T>
    where
        T: 'a;

    type Bytes<'a>
        = ::rkyv::util::AlignedVec
    where
        T: 'a;

    fn bytes(value: &T) -> Result<Self::Bytes<'_>, CodecError> {
        ::rkyv::to_bytes::<::rkyv::rancor::Error>(value)
            .map_err(|e| CodecError::new(CodecPhase::Bytes, e.to_string()))
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        // Force the self-check for T at monomorphization. Redundant with the eager check for
        // concrete annotated types; the actual check for generic instantiations.
        const { assert_root_align_1::<T>() };

        ::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(bytes)
            .map_err(|e| CodecError::new(CodecPhase::View, e.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        ::rkyv::deserialize::<T, ::rkyv::rancor::Error>(view)
            .map_err(|e| CodecError::new(CodecPhase::ToOwned, e.to_string()))
    }
}

// `KeyCodec<T>: ValueCodec<T>` forces `RkyvCodec: ValueCodec<T>`, so the full
// value-side bound set is repeated here (it does not propagate from the marker).
impl<T> KeyCodec<T> for RkyvCodec
where
    T: RkyvKey
        + Sized
        + 'static
        + for<'a> ::rkyv::Serialize<
            ::rkyv::api::high::HighSerializer<
                ::rkyv::util::AlignedVec,
                ::rkyv::ser::allocator::ArenaHandle<'a>,
                ::rkyv::rancor::Error,
            >,
        >,
    ::rkyv::Archived<T>: Sized
        + ::rkyv::Portable
        + for<'a> ::rkyv::bytecheck::CheckBytes<
            ::rkyv::api::high::HighValidator<'a, ::rkyv::rancor::Error>,
        > + ::rkyv::Deserialize<T, ::rkyv::api::high::HighDeserializer<::rkyv::rancor::Error>>,
{
    fn compare(data1: &[u8], data2: &[u8]) -> Ordering {
        const { assert_root_align_1::<T>() }; // does const here mean it's only called at compile time?

        let a = ::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(data1)
            .expect("rkyv key access (lhs)");
        let b = ::rkyv::access::<::rkyv::Archived<T>, ::rkyv::rancor::Error>(data2)
            .expect("rkyv key access (rhs)");

        T::compare_archived(a, b)
    }
}

/// Membership marker for the direct redb-backed rkyv path.
///
/// A type wears this if and only if it went through the rkyv attribute macro (which registers it
/// and forces its own alignment self-check via `assert_root_align_1`), or it is one of the
/// hand-audited floor types in section 5 (types you do not own but want to nest).
///
/// # Safety
/// Implementing this asserts that `Archived<Self>` and every archived object reachable from it have
/// alignment 1 under the pinned rkyv config (little-endian, 32-bit pointer width, unaligned). The
/// macro discharges this for annotated types; the floor impls are explicit audits. Do not implement
/// it by hand for anything outside the floor.
pub unsafe trait RkyvAdmitted {}

/// Compile-time assertion that `Archived<T>`'s root has alignment 1.
///
/// By the alignment max rule this also proves every *inline* archived sub-object of `T` (struct
/// fields, enum payloads, array/tuple elements) has alignment 1. Out-of-line data (vector elements,
/// boxed/mapped targets) is covered separately: each such element type is required to be
/// `RkyvAdmitted`, and every admitted type has its own root checked here — annotated types by a
/// macro-emitted call, floor types by a witness next to their impl.
pub const fn assert_root_align_1<T>()
where
    T: ::rkyv::Archive,
    ::rkyv::Archived<T>: Sized,
{
    let archived_align = ::core::mem::align_of::<::rkyv::Archived<T>>();
    ::const_panic::concat_assert!(
        archived_align == 1,
        "\ntype is not admissible on the direct redb rkyv path",
        "\ntype: ",
        ::core::any::type_name::<T>(),
        "\narchived type: ",
        ::core::any::type_name::<::rkyv::Archived<T>>(),
        "\nrequired alignment: 1",
        "\narchived alignment: ",
        archived_align,
    );
}

macro_rules! admit_leaf {
    ($($t:ty),* $(,)?) => {$(
        unsafe impl RkyvAdmitted for $t {}
        const _: () = assert_root_align_1::<$t>();
    )*};
}

// exactly redb's scalar Value palette
// todo: add `NonZero*` and other common types that rkyv supports.
admit_leaf!(
    u8,
    u16,
    u32,
    u64,
    u128,
    i8,
    i16,
    i32,
    i64,
    i128,
    f32,
    f64,
    bool,
    char,
    (),
);

unsafe impl RkyvAdmitted for String {}
const _: () = assert_root_align_1::<String>();

unsafe impl<T: ?Sized + 'static> RkyvAdmitted for ::core::marker::PhantomData<T> {}
const _: () = assert_root_align_1::<::core::marker::PhantomData<()>>();

// out-of-line: header witnessed once with a concrete element
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Vec<T> {}
const _: () = assert_root_align_1::<Vec<u8>>();

// inline: no witness
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Option<T> {}
unsafe impl<T: RkyvAdmitted, const N: usize> RkyvAdmitted for [T; N] {}

macro_rules! admit_tuple {
    ($($n:ident),+ $(,)?) => {
        unsafe impl<$($n: RkyvAdmitted),+> RkyvAdmitted for ($($n,)+) {}
    };
}
admit_tuple!(A);
admit_tuple!(A, B);
admit_tuple!(A, B, C);
admit_tuple!(A, B, C, D);
admit_tuple!(A, B, C, D, E);
admit_tuple!(A, B, C, D, E, F);
admit_tuple!(A, B, C, D, E, F, G);
admit_tuple!(A, B, C, D, E, F, G, H);
admit_tuple!(A, B, C, D, E, F, G, H, I);
admit_tuple!(A, B, C, D, E, F, G, H, I, J);
admit_tuple!(A, B, C, D, E, F, G, H, I, J, K);
admit_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);

#[doc(hidden)]
#[macro_export]
macro_rules! __redbdber_rkyv_admit {
    ( type($ty:ty); fields($($field:ty),* $(,)?); ) => {
        // membership + the admission graph as a plain where-clause
        unsafe impl $crate::logical::encoding::rkyv::RkyvAdmitted for $ty
        where
            $($field: $crate::logical::encoding::rkyv::RkyvAdmitted,)*
        {}

        // eager self-check for this concrete type
        const _: () = $crate::logical::encoding::rkyv::assert_root_align_1::<$ty>();
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __redbdber_rkyv_admit_key {
    ( type($ty:ty); fields($($field:ty),* $(,)?); ) => {
        $crate::__redbdber_rkyv_admit! { type($ty); fields($($field),*); }
        impl $crate::logical::encoding::rkyv::RkyvKey for $ty {}
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __redbdber_rkyv_admit_generic {
    ( impl<$($g:tt)*> type($ty:ty); fields($($field:ty),* $(,)?); where($($w:tt)*); ) => {
        unsafe impl<$($g)*> $crate::logical::encoding::rkyv::RkyvAdmitted for $ty
        where
            $($field: $crate::logical::encoding::rkyv::RkyvAdmitted,)*
            $($w)*
        {}
    };
}
