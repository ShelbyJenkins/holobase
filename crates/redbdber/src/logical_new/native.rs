//! RedbDber - Native logical types
//! =================================
//!
//! Defines root codecs, schemas, placement proofs, and archived comparison for
//! the supported standard-library types.

use super::__private::{assert_storable, RkyvAdmitted};
use super::*;
use core::{
    marker::PhantomData,
    num::{
        NonZeroI128, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI8, NonZeroU128, NonZeroU16,
        NonZeroU32, NonZeroU64, NonZeroU8,
    },
};

trait RkyvRootCodec: ::rkyv::Archive<Archived: Sized> + Sized {
    fn rkyv_bytes(&self) -> Result<::rkyv::util::AlignedVec, CodecErr>;

    fn rkyv_view(bytes: &[u8]) -> Result<&::rkyv::Archived<Self>, CodecErr>;

    fn rkyv_to_owned(view: &::rkyv::Archived<Self>) -> Result<Self, CodecErr>;
}

impl<T> RkyvRootCodec for T
where
    T: ::rkyv::Archive<Archived: Sized>
        + for<'a> ::rkyv::Serialize<
            ::rkyv::api::high::HighSerializer<
                ::rkyv::util::AlignedVec,
                ::rkyv::ser::allocator::ArenaHandle<'a>,
                ::rkyv::rancor::Error,
            >,
        >,
    ::rkyv::Archived<T>: for<'a> ::rkyv::bytecheck::CheckBytes<
            ::rkyv::api::high::HighValidator<'a, ::rkyv::rancor::Error>,
        > + ::rkyv::Deserialize<T, ::rkyv::api::high::HighDeserializer<::rkyv::rancor::Error>>,
{
    fn rkyv_bytes(&self) -> Result<::rkyv::util::AlignedVec, CodecErr> {
        ::rkyv::to_bytes::<::rkyv::rancor::Error>(self)
            .map_err(|error| CodecErr::new(CodecPhase::Bytes, error.to_string()))
    }

    fn rkyv_view(bytes: &[u8]) -> Result<&::rkyv::Archived<Self>, CodecErr> {
        ::rkyv::access::<::rkyv::Archived<Self>, ::rkyv::rancor::Error>(bytes)
            .map_err(|error| CodecErr::new(CodecPhase::View, error.to_string()))
    }

    fn rkyv_to_owned(view: &::rkyv::Archived<Self>) -> Result<Self, CodecErr> {
        ::rkyv::deserialize::<Self, ::rkyv::rancor::Error>(view)
            .map_err(|error| CodecErr::new(CodecPhase::ToOwned, error.to_string()))
    }
}

macro_rules! rkyv_root_codec {
    () => {
        type Input = Self;
        type Owned = Self;
        type View<'a> = &'a ::rkyv::Archived<Self>;
        type Bytes<'a> = ::rkyv::util::AlignedVec;

        fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> ::core::cmp::Ordering {
            Self::cmp_archived(*left, *right)
        }

        fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
            const {
                assert_storable::<Self>();
            }

            <Self as RkyvRootCodec>::rkyv_bytes(value)
        }

        fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
            const {
                assert_storable::<Self>();
            }

            <Self as RkyvRootCodec>::rkyv_view(bytes)
        }

        fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
            <Self as RkyvRootCodec>::rkyv_to_owned(view)
        }
    };
}

macro_rules! native_scalar_storage {
    ($(($type:ty, $token:ty, $compare:expr, $archived_compare:expr)),* $(,)?) => {
        $(
            impl Storable for $type {
                type Schema = Leaf<$token>;
                type Input = $type;
                type Owned = $type;
                type View<'a> = $type;
                type Bytes<'a> = [u8; ::core::mem::size_of::<$type>()];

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

                fn fixed_width() -> Option<usize> {
                    Some(::core::mem::size_of::<$type>())
                }

                fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
                    Ok((*value).to_le_bytes())
                }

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
            impl Storable for $nonzero {
                type Schema = Leaf<$token>;
                type Input = $nonzero;
                type Owned = $nonzero;
                type View<'a> = $nonzero;
                type Bytes<'a> = [u8; ::core::mem::size_of::<$primitive>()];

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

impl Storable for String {
    type Schema = Leaf<TS!(string)>;
    type Input = str;
    type Owned = String;
    type View<'a> = &'a str;
    type Bytes<'a> = &'a str;

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        (*left).cmp(*right)
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        left.as_bytes().cmp(right.as_bytes())
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        ::core::str::from_utf8(bytes)
            .map_err(|error| CodecErr::new(CodecPhase::View, error.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(view.to_owned())
    }
}

unsafe impl RkyvAdmitted for String {
    const STRUCTURE_CHECK: () = ();
}

const _: () = assert_storable::<String>();

impl Storable for bool {
    type Schema = Leaf<TS!(bool)>;
    type Input = bool;
    type Owned = bool;
    type View<'a> = bool;
    type Bytes<'a> = [u8; 1];

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        left.cmp(right)
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        left.cmp(right)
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

const _: () = assert_storable::<bool>();

impl Storable for char {
    type Schema = Leaf<TS!(char)>;
    type Input = char;
    type Owned = char;
    type View<'a> = char;
    type Bytes<'a> = [u8; 3];

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        left.cmp(right)
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        left.cmp(right)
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

const _: () = assert_storable::<char>();

impl Storable for () {
    type Schema = Leaf<TS!(unit)>;
    type Input = ();
    type Owned = ();
    type View<'a> = ();
    type Bytes<'a> = &'a [u8];

    fn cmp_view(_left: &Self::View<'_>, _right: &Self::View<'_>) -> core::cmp::Ordering {
        core::cmp::Ordering::Equal
    }

    fn cmp_archived(
        _left: &::rkyv::Archived<Self>,
        _right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        core::cmp::Ordering::Equal
    }

    fn fixed_width() -> Option<usize> {
        Some(0)
    }

    fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(&[])
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        if bytes.is_empty() {
            Ok(())
        } else {
            Err(CodecErr::new(
                CodecPhase::View,
                format!("expected 0 bytes, got {}", bytes.len()),
            ))
        }
    }

    fn to_owned(_: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(())
    }
}

unsafe impl RkyvAdmitted for () {
    const STRUCTURE_CHECK: () = ();
}

const _: () = assert_storable::<()>();

unsafe impl<T: Storable, const N: usize> RkyvAdmitted for [T; N]
where
    Self: RkyvRootCodec + ::rkyv::Archive<Archived = [::rkyv::Archived<T>; N]>,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
    };
}

impl<T: Storable, const N: usize> Storable for [T; N]
where
    Self: RkyvRootCodec + ::rkyv::Archive<Archived = [::rkyv::Archived<T>; N]>,
{
    type Schema = Array<T, N>;

    rkyv_root_codec!();

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        for (left, right) in left.iter().zip(right) {
            let ordering = T::cmp_archived(left, right);
            if ordering != core::cmp::Ordering::Equal {
                return ordering;
            }
        }

        core::cmp::Ordering::Equal
    }
}

const _: () = assert_storable::<[u8; 1]>();

macro_rules! native_tuple {
    ($(($archived:ident; $($element:ident : $field:tt),+)),+ $(,)?) => {
        $(
            impl<$($element: Storable),+> TupleSchema for ($($element,)+) {
                const ELEMENTS: &'static [ElementDesc] = &[
                    $(ElementDesc::of::<$element>()),+
                ];
            }

            unsafe impl<$($element: Storable),+> RkyvAdmitted for ($($element,)+)
            where
                Self: RkyvRootCodec + ::rkyv::Archive<Archived = ::rkyv::tuple::$archived<$(::rkyv::Archived<$element>),+>>,
            {
                const STRUCTURE_CHECK: () = {
                    $(assert_storable::<$element>();)+
                };
            }

            impl<$($element: Storable),+> Storable for ($($element,)+)
            where
                Self: RkyvRootCodec + ::rkyv::Archive<
                    Archived = ::rkyv::tuple::$archived<
                        $(::rkyv::Archived<$element>),+
                    >,
                >,
            {
                type Schema = Tuple<Self>;

                rkyv_root_codec!();

                fn cmp_archived(
                    left: &::rkyv::Archived<Self>,
                    right: &::rkyv::Archived<Self>,
                ) -> core::cmp::Ordering {
                    $(
                        let ordering = <$element as Storable>::cmp_archived(
                            &left.$field,
                            &right.$field,
                        );
                        if ordering != core::cmp::Ordering::Equal {
                            return ordering;
                        }
                    )+

                    core::cmp::Ordering::Equal
                }
            }
        )+
    };
}

native_tuple!(
    (ArchivedTuple1; A: 0),
    (ArchivedTuple2; A: 0, B: 1),
    (ArchivedTuple3; A: 0, B: 1, C: 2),
    (ArchivedTuple4; A: 0, B: 1, C: 2, D: 3),
    (ArchivedTuple5; A: 0, B: 1, C: 2, D: 3, E: 4),
    (ArchivedTuple6; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5),
    (ArchivedTuple7; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6),
    (ArchivedTuple8; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7),
    (ArchivedTuple9; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8),
    (ArchivedTuple10; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8, J: 9),
    (
        ArchivedTuple11;
        A: 0,
        B: 1,
        C: 2,
        D: 3,
        E: 4,
        F: 5,
        G: 6,
        H: 7,
        I: 8,
        J: 9,
        K: 10
    ),
    (
        ArchivedTuple12;
        A: 0,
        B: 1,
        C: 2,
        D: 3,
        E: 4,
        F: 5,
        G: 6,
        H: 7,
        I: 8,
        J: 9,
        K: 10,
        L: 11
    ),
);

unsafe impl<T: ?Sized + 'static> RkyvAdmitted for PhantomData<T> {
    const STRUCTURE_CHECK: () = ();
}

impl<T: ?Sized + 'static> Storable for PhantomData<T> {
    type Schema = Leaf<TS!(phantom)>;
    type Input = Self;
    type Owned = Self;
    type View<'a> = Self;
    type Bytes<'a> = &'a [u8];

    fn cmp_view(_left: &Self::View<'_>, _right: &Self::View<'_>) -> core::cmp::Ordering {
        core::cmp::Ordering::Equal
    }

    fn cmp_archived(
        _left: &::rkyv::Archived<Self>,
        _right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        core::cmp::Ordering::Equal
    }

    fn fixed_width() -> Option<usize> {
        Some(0)
    }

    fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(&[])
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        if bytes.is_empty() {
            Ok(PhantomData)
        } else {
            Err(CodecErr::new(
                CodecPhase::View,
                format!("expected 0 bytes, got {}", bytes.len()),
            ))
        }
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(view)
    }
}

const _: () = assert_storable::<PhantomData<()>>();

unsafe impl<T: Storable> RkyvAdmitted for Vec<T>
where
    Self: RkyvRootCodec + ::rkyv::Archive<Archived = ::rkyv::vec::ArchivedVec<::rkyv::Archived<T>>>,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
    };
}

impl<T: Storable> Storable for Vec<T>
where
    Self: RkyvRootCodec + ::rkyv::Archive<Archived = ::rkyv::vec::ArchivedVec<::rkyv::Archived<T>>>,
{
    type Schema = Sequence<T>;

    rkyv_root_codec!();

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        let mut left = left.iter();
        let mut right = right.iter();

        loop {
            match (left.next(), right.next()) {
                (Some(left), Some(right)) => {
                    let ordering = T::cmp_archived(left, right);
                    if ordering != core::cmp::Ordering::Equal {
                        return ordering;
                    }
                }
                (Some(_), None) => return core::cmp::Ordering::Greater,
                (None, Some(_)) => return core::cmp::Ordering::Less,
                (None, None) => return core::cmp::Ordering::Equal,
            }
        }
    }
}

const _: () = assert_storable::<Vec<u8>>();

unsafe impl<T: Storable> RkyvAdmitted for Option<T>
where
    Self: RkyvRootCodec
        + ::rkyv::Archive<Archived = ::rkyv::option::ArchivedOption<::rkyv::Archived<T>>>,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
    };
}

impl<T: Storable> Storable for Option<T>
where
    Self: RkyvRootCodec
        + ::rkyv::Archive<Archived = ::rkyv::option::ArchivedOption<::rkyv::Archived<T>>>,
{
    type Schema = Optional<T>;

    rkyv_root_codec!();

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        match (left.as_ref(), right.as_ref()) {
            (None, None) => core::cmp::Ordering::Equal,
            (None, Some(_)) => core::cmp::Ordering::Less,
            (Some(_), None) => core::cmp::Ordering::Greater,
            (Some(left), Some(right)) => T::cmp_archived(left, right),
        }
    }
}

const _: () = assert_storable::<Option<u8>>();

impl<T: Storable, E: Storable> VariantSchema<TS!(Ok)> for Result<T, E> {
    type Payload = Tuple<(T,)>;
}

impl<T: Storable, E: Storable> VariantSchema<TS!(Err)> for Result<T, E> {
    type Payload = Tuple<(E,)>;
}

impl<T: Storable, E: Storable> VariantsSchema for Result<T, E> {
    const VARIANTS: &'static [VariantDesc<Self>] =
        &[VariantDesc::of::<TS!(Ok)>(), VariantDesc::of::<TS!(Err)>()];
}

unsafe impl<T: Storable, E: Storable> RkyvAdmitted for Result<T, E>
where
    Self: RkyvRootCodec
        + ::rkyv::Archive<
            Archived = ::rkyv::result::ArchivedResult<::rkyv::Archived<T>, ::rkyv::Archived<E>>,
        >,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
        assert_storable::<E>();
    };
}

impl<T: Storable, E: Storable> Storable for Result<T, E>
where
    Self: RkyvRootCodec
        + ::rkyv::Archive<
            Archived = ::rkyv::result::ArchivedResult<::rkyv::Archived<T>, ::rkyv::Archived<E>>,
        >,
{
    type Schema = Variants<Self>;

    rkyv_root_codec!();

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        match (left.as_ref(), right.as_ref()) {
            (Ok(left), Ok(right)) => T::cmp_archived(left, right),
            (Ok(_), Err(_)) => core::cmp::Ordering::Less,
            (Err(_), Ok(_)) => core::cmp::Ordering::Greater,
            (Err(left), Err(right)) => E::cmp_archived(left, right),
        }
    }
}

const _: () = assert_storable::<Result<u8, u8>>();

unsafe impl<T: Storable> RkyvAdmitted for Box<T>
where
    Self:
        RkyvRootCodec + ::rkyv::Archive<Archived = ::rkyv::boxed::ArchivedBox<::rkyv::Archived<T>>>,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
    };
}

impl<T: Storable> Storable for Box<T>
where
    Self:
        RkyvRootCodec + ::rkyv::Archive<Archived = ::rkyv::boxed::ArchivedBox<::rkyv::Archived<T>>>,
{
    type Schema = Boxed<T>;

    rkyv_root_codec!();

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        T::cmp_archived(left.as_ref(), right.as_ref())
    }
}

const _: () = assert_storable::<Box<u8>>();
