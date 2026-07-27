//! RedbDber - Native logical types
//! =================================
//!
//! Defines project-owned root codecs and the audited admission and ordering
//! floor for supported foreign types. Bare tuples are admitted and ordered only
//! in nested archived positions, at arities one through twelve.

use super::*;
use core::num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroU8, NonZeroU16, NonZeroU32,
    NonZeroU64, NonZeroU128,
};

macro_rules! native_scalar_storage {
    ($(($t:ty, $compare:expr)),* $(,)?) => {
        $(
            impl Storable for $t {
                const SCHEMA: &'static Schema = <Self as RkyvAdmitted>::SCHEMA;
                type Input = $t;
                type Owned = $t;
                type View<'a> = $t;
                type Bytes<'a> = [u8; ::core::mem::size_of::<$t>()];

                fn cmp_view(
                    left: &Self::View<'_>,
                    right: &Self::View<'_>,
                ) -> ::core::cmp::Ordering {
                    let compare: fn(&$t, &$t) -> ::core::cmp::Ordering = $compare;
                    compare(left, right)
                }

                fn fixed_width() -> Option<usize> {
                    Some(::core::mem::size_of::<$t>())
                }

                fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
                    let bytes: Self::Bytes<'_> = (*value).to_le_bytes();

                    Ok(bytes)
                }

                fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
                    let array: Self::Bytes<'_> = bytes.try_into().map_err(|_| {
                        CodecErr::new(
                            CodecPhase::View,
                            format!(
                                "expected {} bytes, got {}",
                                ::core::mem::size_of::<$t>(),
                                bytes.len(),
                            ),
                        )
                    })?;

                    let value: Self::View<'_> = <$t>::from_le_bytes(array);

                    Ok(value)
                }

                fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
                    Ok(view)
                }
            }

            unsafe impl RkyvAdmitted for $t {
                const SCHEMA: &'static Schema =
                    &Schema::Leaf(stringify!($t));

                const STRUCTURE_CHECK: () = {};
            }

            const _: () = assert_admitted::<$t>();
        )*
    };
}

macro_rules! native_archived_order {
    ($t:ty, $compare:expr) => {
        impl ArchivedOrd for $t {
            fn cmp_archived_field(
                left: &::rkyv::Archived<Self>,
                right: &::rkyv::Archived<Self>,
            ) -> ::core::cmp::Ordering {
                let compare: fn(
                    &::rkyv::Archived<Self>,
                    &::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering = $compare;

                compare(left, right)
            }
        }
    };
}

macro_rules! native_scalar {
    ($($t:ty),* $(,)?) => {
        native_scalar_storage!($(($t, |left: &$t, right: &$t| left.cmp(right))),*);

        $(
            native_archived_order!($t, |left, right| left.cmp(right));
        )*
    };
}

native_scalar!(u8, u16, u32, u64, u128, i8, i16, i32, i64, i128,);

native_scalar_storage!(
    (f32, |left: &f32, right: &f32| left.total_cmp(right)),
    (f64, |left: &f64, right: &f64| left.total_cmp(right)),
);

native_archived_order!(f32, |left, right| {
    left.to_native().total_cmp(&right.to_native())
});
native_archived_order!(f64, |left, right| {
    left.to_native().total_cmp(&right.to_native())
});

macro_rules! native_nonzero {
    (@archived_order $nonzero:ident, direct) => {
        native_archived_order!($nonzero, |left, right| left.cmp(right));
    };
    (@archived_order $nonzero:ident, to_native) => {
        native_archived_order!($nonzero, |left, right| {
            left.to_native().cmp(&right.to_native())
        });
    };
    ($(($nonzero:ident, $primitive:ident, $schema:literal, $archived_order:ident)),* $(,)?) => {
        $(
            impl Storable for $nonzero {
                const SCHEMA: &'static Schema = <Self as RkyvAdmitted>::SCHEMA;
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
                const SCHEMA: &'static Schema = &Schema::Leaf($schema);

                const STRUCTURE_CHECK: () = {};
            }

            const _: () = assert_admitted::<$nonzero>();

            native_nonzero!(@archived_order $nonzero, $archived_order);
        )*
    };
}

// The schema tokens are explicit because they are persistent identities.
// One-byte archived integers compare directly; wider archived integers first
// convert from their archived endian representation.
native_nonzero!(
    (NonZeroU8, u8, "nonzero_u8", direct),
    (NonZeroU16, u16, "nonzero_u16", to_native),
    (NonZeroU32, u32, "nonzero_u32", to_native),
    (NonZeroU64, u64, "nonzero_u64", to_native),
    (NonZeroU128, u128, "nonzero_u128", to_native),
    (NonZeroI8, i8, "nonzero_i8", direct),
    (NonZeroI16, i16, "nonzero_i16", to_native),
    (NonZeroI32, i32, "nonzero_i32", to_native),
    (NonZeroI64, i64, "nonzero_i64", to_native),
    (NonZeroI128, i128, "nonzero_i128", to_native),
);

// Vec<u8> and [u8] are stored as raw byte strings. The difference between
// them is only the input ownership.

impl Storable for Vec<u8> {
    const SCHEMA: &'static Schema = <[u8] as Storable>::SCHEMA;
    type Input = Vec<u8>;
    type Owned = Vec<u8>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = &'a [u8];

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        <[u8] as Storable>::cmp_view(left, right)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        <[u8] as Storable>::bytes(value.as_slice())
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        <[u8] as Storable>::view(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        <[u8] as Storable>::to_owned(view)
    }
}

impl Storable for [u8] {
    const SCHEMA: &'static Schema = &Schema::Leaf("bytes");
    type Input = [u8];
    type Owned = Vec<u8>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = &'a [u8];

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        (*left).cmp(*right)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        Ok(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(view.to_owned())
    }
}

// String and str are special cases.
// Both are stored as str. The difference between them is only the input.

// String
impl Storable for String {
    const SCHEMA: &'static Schema = <str as Storable>::SCHEMA;
    type Input = String;
    type Owned = String;
    type View<'a> = &'a str;
    type Bytes<'a> = &'a str;

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> ::core::cmp::Ordering {
        <str as Storable>::cmp_view(left, right)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        <str as Storable>::bytes(value.as_str())
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        <str as Storable>::view(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        <str as Storable>::to_owned(view)
    }
}

unsafe impl RkyvAdmitted for String {
    const SCHEMA: &'static Schema = &Schema::Leaf("string");

    const STRUCTURE_CHECK: () = {};
}

const _: () = assert_admitted::<String>();

native_archived_order!(String, |left, right| {
    left.as_bytes().cmp(right.as_bytes())
});

// Str
impl Storable for str {
    const SCHEMA: &'static Schema = <String as RkyvAdmitted>::SCHEMA;
    type Input = str;
    type Owned = String;
    type View<'a> = &'a str;
    type Bytes<'a> = &'a str;

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> ::core::cmp::Ordering {
        (*left).cmp(*right)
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

// Bool
impl Storable for bool {
    const SCHEMA: &'static Schema = <bool as RkyvAdmitted>::SCHEMA;
    type Input = bool;
    type Owned = bool;
    type View<'a> = bool;
    type Bytes<'a> = [u8; 1];

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> ::core::cmp::Ordering {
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
    const SCHEMA: &'static Schema = &Schema::Leaf("bool");

    const STRUCTURE_CHECK: () = {};
}

const _: () = assert_admitted::<bool>();

native_archived_order!(bool, |left, right| left.cmp(right));

// Char
impl Storable for char {
    const SCHEMA: &'static Schema = <char as RkyvAdmitted>::SCHEMA;
    type Input = char;
    type Owned = char;
    type View<'a> = char;
    type Bytes<'a> = [u8; 3];

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> ::core::cmp::Ordering {
        left.cmp(right)
    }

    fn fixed_width() -> Option<usize> {
        Some(3)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        let [b0, b1, b2, _] = u32::from(*value).to_le_bytes();
        Ok([b0, b1, b2])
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
    const SCHEMA: &'static Schema = &Schema::Leaf("char");

    const STRUCTURE_CHECK: () = {};
}

const _: () = assert_admitted::<char>();

native_archived_order!(char, |left, right| left.cmp(right));

// Unit
impl Storable for () {
    const SCHEMA: &'static Schema = <() as RkyvAdmitted>::SCHEMA;
    type Input = ();
    type Owned = ();
    type View<'a> = ();
    type Bytes<'a> = &'a [u8];

    fn cmp_view(_left: &Self::View<'_>, _right: &Self::View<'_>) -> ::core::cmp::Ordering {
        ::core::cmp::Ordering::Equal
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
    const SCHEMA: &'static Schema = &Schema::Leaf("unit");

    const STRUCTURE_CHECK: () = {};
}

const _: () = assert_admitted::<()>();

native_archived_order!((), |_left, _right| ::core::cmp::Ordering::Equal);

// Fixed-width array
impl<const N: usize> Storable for [u8; N] {
    const SCHEMA: &'static Schema = <Self as RkyvAdmitted>::SCHEMA;
    type Input = [u8; N];
    type Owned = [u8; N];
    type View<'a> = &'a [u8; N];
    type Bytes<'a> = &'a [u8; N];

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> ::core::cmp::Ordering {
        left.as_slice().cmp(right.as_slice())
    }

    fn fixed_width() -> Option<usize> {
        Some(N)
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        bytes.try_into().map_err(|_| {
            CodecErr::new(
                CodecPhase::View,
                format!("expected {} bytes, got {}", N, bytes.len()),
            )
        })
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        Ok(*view)
    }
}

// No eager witness is useful for arrays: archived alignment is inherited
// from the inline element, which each admitted element checks for itself.
unsafe impl<T: RkyvAdmitted, const N: usize> RkyvAdmitted for [T; N] {
    const SCHEMA: &'static Schema = &Schema::Array(N as u64, T::SCHEMA);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

impl<T: ArchivedOrd, const N: usize> ArchivedOrd for [T; N] {
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        for (left, right) in left.iter().zip(right) {
            let order = T::cmp_archived_field(left, right);
            if order != ::core::cmp::Ordering::Equal {
                return order;
            }
        }

        ::core::cmp::Ordering::Equal
    }
}

// Tuple payloads are admitted only in archived field position. They intentionally
// have no Storable root implementation.
macro_rules! native_tuple_floor {
    ($(($($element:ident : $field:tt),+)),+ $(,)?) => {
        $(
            unsafe impl<$($element: RkyvAdmitted),+> RkyvAdmitted
                for ($($element,)+)
            {
                const SCHEMA: &'static Schema = &Schema::Tuple(&[
                    $(<$element as RkyvAdmitted>::SCHEMA),+
                ]);

                const STRUCTURE_CHECK: () = {
                    $(assert_admitted::<$element>();)+
                };
            }

            impl<$($element: ArchivedOrd),+> ArchivedOrd for ($($element,)+) {
                fn cmp_archived_field(
                    left: &::rkyv::Archived<Self>,
                    right: &::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    $(
                        let order = <$element as ArchivedOrd>::cmp_archived_field(
                            &left.$field,
                            &right.$field,
                        );
                        if order != ::core::cmp::Ordering::Equal {
                            return order;
                        }
                    )+

                    ::core::cmp::Ordering::Equal
                }
            }
        )+
    };
}

// No eager witness is useful for tuples: their archived alignment is the
// maximum of their inline element alignments, and each element self-checks.
native_tuple_floor!(
    (A: 0),
    (A: 0, B: 1),
    (A: 0, B: 1, C: 2),
    (A: 0, B: 1, C: 2, D: 3),
    (A: 0, B: 1, C: 2, D: 3, E: 4),
    (A: 0, B: 1, C: 2, D: 3, E: 4, F: 5),
    (A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6),
    (A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7),
    (A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8),
    (A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8, J: 9),
    (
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

// T is erased on purpose; a marker type parameter must not leak into schema identity.
unsafe impl<T: ?Sized + 'static> RkyvAdmitted for PhantomData<T> {
    const SCHEMA: &'static Schema = &Schema::Leaf("phantom");

    const STRUCTURE_CHECK: () = ();
}

impl<T: ?Sized + 'static> ArchivedOrd for PhantomData<T> {
    fn cmp_archived_field(
        _left: &::rkyv::Archived<Self>,
        _right: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        ::core::cmp::Ordering::Equal
    }
}

const _: () = assert_admitted::<PhantomData<()>>();

// General containers are admitted only as reachable archived fields.
// Vec<u8> separately supports a standalone raw-byte root.

// Vec
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Vec<T> {
    const SCHEMA: &'static Schema = &Schema::Sequence(T::SCHEMA);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

const _: () = assert_admitted::<Vec<u8>>();

impl<T: ArchivedOrd> ArchivedOrd for Vec<T> {
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        let mut left = left.iter();
        let mut right = right.iter();

        loop {
            match (left.next(), right.next()) {
                (Some(left), Some(right)) => {
                    let order = T::cmp_archived_field(left, right);
                    if order != ::core::cmp::Ordering::Equal {
                        return order;
                    }
                }
                (Some(_), None) => return ::core::cmp::Ordering::Greater,
                (None, Some(_)) => return ::core::cmp::Ordering::Less,
                (None, None) => return ::core::cmp::Ordering::Equal,
            }
        }
    }
}

// Option
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Option<T> {
    const SCHEMA: &'static Schema = &Schema::Optional(T::SCHEMA);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

const _: () = assert_admitted::<Option<u8>>();

impl<T: ArchivedOrd> ArchivedOrd for Option<T> {
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        match (left.as_ref(), right.as_ref()) {
            (None, None) => ::core::cmp::Ordering::Equal,
            (None, Some(_)) => ::core::cmp::Ordering::Less,
            (Some(_), None) => ::core::cmp::Ordering::Greater,
            (Some(left), Some(right)) => T::cmp_archived_field(left, right),
        }
    }
}

// Result
unsafe impl<T: RkyvAdmitted, E: RkyvAdmitted> RkyvAdmitted for Result<T, E> {
    const SCHEMA: &'static Schema = &Schema::Variants(&[
        const {
            match SchemaEntry::try_new("Ok", &Schema::Tuple(&[<T as RkyvAdmitted>::SCHEMA])) {
                Ok(entry) => entry,
                Err(_) => panic!("native Result schema entry name must be valid"),
            }
        },
        const {
            match SchemaEntry::try_new("Err", &Schema::Tuple(&[<E as RkyvAdmitted>::SCHEMA])) {
                Ok(entry) => entry,
                Err(_) => panic!("native Result schema entry name must be valid"),
            }
        },
    ]);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
        assert_admitted::<E>();
    };
}

const _: () = assert_admitted::<Result<u8, u8>>();

impl<T: ArchivedOrd, E: ArchivedOrd> ArchivedOrd for Result<T, E> {
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        match (left.as_ref(), right.as_ref()) {
            (Ok(left), Ok(right)) => T::cmp_archived_field(left, right),
            (Ok(_), Err(_)) => core::cmp::Ordering::Less,
            (Err(_), Ok(_)) => core::cmp::Ordering::Greater,
            (Err(left), Err(right)) => E::cmp_archived_field(left, right),
        }
    }
}

// Box
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Box<T> {
    const SCHEMA: &'static Schema = &Schema::Boxed(T::SCHEMA);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

const _: () = assert_admitted::<Box<u8>>();

impl<T: ArchivedOrd> ArchivedOrd for Box<T> {
    fn cmp_archived_field(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        T::cmp_archived_field(left.as_ref(), right.as_ref())
    }
}
