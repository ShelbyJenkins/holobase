//! RedbDber - Native logical types
//! =================================
//!
//! Defines project-owned root codecs and the audited admission and ordering
//! floor for supported foreign types. Bare tuples are admitted and ordered only
//! in nested archived positions, at arities one through twelve.

use super::*;

macro_rules! native_scalar_storage {
    ($($t:ty),* $(,)?) => {
        $(
            impl Storable for $t {
                const STORAGE_SCHEMA: &'static StorageSchema = <Self as RkyvAdmitted>::SCHEMA;
                type Input = $t;
                type Owned = $t;
                type View<'a> = $t;
                type Bytes<'a> = [u8; ::core::mem::size_of::<$t>()];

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
                const SCHEMA: &'static StorageSchema =
                    &StorageSchema::Leaf(stringify!($t));

                const STRUCTURE_CHECK: () = {};
            }

            const _: () = assert_admitted::<$t>();
        )*
    };
}

macro_rules! native_scalar_order {
    ($($t:ty),* $(,)?) => {
        native_scalar_storage!($($t),*);

        $(
            impl Orderable for $t {
                const ORDER_SCHEMA: &'static OrderSchema =
                    &OrderSchema::Leaf(stringify!($t));
            }

            impl ArchivedOrd for $t {
                fn cmp_archived_field(
                    a: &::rkyv::Archived<Self>,
                    b: &::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    a.cmp(b)
                }
            }

            impl KeyOrd for $t {
                fn cmp_view(
                    a: &Self::View<'_>,
                    b: &Self::View<'_>,
                ) -> ::core::cmp::Ordering {
                    a.cmp(b)
                }
            }
        )*
    };
}

native_scalar_order!(u8, u16, u32, u64, u128, i8, i16, i32, i64, i128,);

native_scalar_storage!(f32, f64);

// String and str are special cases.
// Both are stored as str. The difference between them is only the input.

// String
impl Storable for String {
    const STORAGE_SCHEMA: &'static StorageSchema = <str as Storable>::STORAGE_SCHEMA;
    type Input = String;
    type Owned = String;
    type View<'a> = &'a str;
    type Bytes<'a> = &'a str;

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
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("string");

    const STRUCTURE_CHECK: () = {};
}

const _: () = assert_admitted::<String>();

impl Orderable for String {
    const ORDER_SCHEMA: &'static OrderSchema = <str as Orderable>::ORDER_SCHEMA;
}

impl KeyOrd for String {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        <str as KeyOrd>::cmp_view(a, b)
    }
}

impl ArchivedOrd for String {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        a.as_bytes().cmp(b.as_bytes())
    }
}

// Str
impl Storable for str {
    const STORAGE_SCHEMA: &'static StorageSchema = <String as RkyvAdmitted>::SCHEMA;
    type Input = str;
    type Owned = String;
    type View<'a> = &'a str;
    type Bytes<'a> = &'a str;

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

impl Orderable for str {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Leaf("str");
}

impl KeyOrd for str {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        (*a).cmp(*b)
    }
}

// Bool
impl Storable for bool {
    const STORAGE_SCHEMA: &'static StorageSchema = <bool as RkyvAdmitted>::SCHEMA;
    type Input = bool;
    type Owned = bool;
    type View<'a> = bool;
    type Bytes<'a> = [u8; 1];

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
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("bool");

    const STRUCTURE_CHECK: () = {};
}

const _: () = assert_admitted::<bool>();

impl Orderable for bool {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Leaf("bool");
}

impl ArchivedOrd for bool {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        a.cmp(b)
    }
}

impl KeyOrd for bool {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        a.cmp(b)
    }
}

// Char
impl Storable for char {
    const STORAGE_SCHEMA: &'static StorageSchema = <char as RkyvAdmitted>::SCHEMA;
    type Input = char;
    type Owned = char;
    type View<'a> = char;
    type Bytes<'a> = [u8; 3];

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
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("char");

    const STRUCTURE_CHECK: () = {};
}

const _: () = assert_admitted::<char>();

impl Orderable for char {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Leaf("char");
}

impl ArchivedOrd for char {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        a.cmp(b)
    }
}

impl KeyOrd for char {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        a.cmp(b)
    }
}

// Unit
impl Storable for () {
    const STORAGE_SCHEMA: &'static StorageSchema = <() as RkyvAdmitted>::SCHEMA;
    type Input = ();
    type Owned = ();
    type View<'a> = ();
    type Bytes<'a> = &'a [u8];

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
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("unit");

    const STRUCTURE_CHECK: () = {};
}

const _: () = assert_admitted::<()>();

impl Orderable for () {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Leaf("unit");
}

impl ArchivedOrd for () {
    fn cmp_archived_field(
        _a: &::rkyv::Archived<Self>,
        _b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        ::core::cmp::Ordering::Equal
    }
}

impl KeyOrd for () {
    fn cmp_view(_a: &Self::View<'_>, _b: &Self::View<'_>) -> ::core::cmp::Ordering {
        ::core::cmp::Ordering::Equal
    }
}

// Fixed-width array
impl<const N: usize> Storable for [u8; N] {
    const STORAGE_SCHEMA: &'static StorageSchema = <Self as RkyvAdmitted>::SCHEMA;
    type Input = [u8; N];
    type Owned = [u8; N];
    type View<'a> = &'a [u8; N];
    type Bytes<'a> = &'a [u8; N];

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
    const SCHEMA: &'static StorageSchema = &StorageSchema::Array(N as u64, T::SCHEMA);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

impl<T: Orderable, const N: usize> Orderable for [T; N] {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Seq(T::ORDER_SCHEMA);
}

impl<const N: usize> KeyOrd for [u8; N] {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        a.as_slice().cmp(b.as_slice())
    }
}

impl<T: ArchivedOrd, const N: usize> ArchivedOrd for [T; N] {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>, // &[Archived<T>; N]
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        for (x, y) in a.iter().zip(b.iter()) {
            match <T as ArchivedOrd>::cmp_archived_field(x, y) {
                ::core::cmp::Ordering::Equal => {}
                ord => return ord,
            }
        }
        ::core::cmp::Ordering::Equal
    }
}

// Tuple payloads are admitted only in archived field position. They intentionally
// have no Storable or KeyOrd root implementation.
macro_rules! native_tuple_floor {
    ($(($($element:ident : $field:tt),+)),+ $(,)?) => {
        $(
            unsafe impl<$($element: RkyvAdmitted),+> RkyvAdmitted
                for ($($element,)+)
            {
                const SCHEMA: &'static StorageSchema = &StorageSchema::Tuple(&[
                    $(<$element as RkyvAdmitted>::SCHEMA),+
                ]);

                const STRUCTURE_CHECK: () = {
                    $(assert_admitted::<$element>();)+
                };
            }

            impl<$($element: Orderable),+> Orderable for ($($element,)+) {
                const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Tuple(&[
                    $(<$element as Orderable>::ORDER_SCHEMA),+
                ]);
            }

            // `Archived<Self>` resolves to rkyv's `ArchivedTupleN`; its
            // fields remain positional.
            impl<$($element: ArchivedOrd),+> ArchivedOrd for ($($element,)+) {
                fn cmp_archived_field(
                    a: &::rkyv::Archived<Self>,
                    b: &::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    $(
                        match <$element as ArchivedOrd>::cmp_archived_field(
                            &a.$field,
                            &b.$field,
                        ) {
                            ::core::cmp::Ordering::Equal => {}
                            ordering => return ordering,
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

// T is erased on purpose — a marker's identity must not leak into storage id.
unsafe impl<T: ?Sized + 'static> RkyvAdmitted for PhantomData<T> {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("phantom");

    const STRUCTURE_CHECK: () = ();
}

const _: () = assert_admitted::<PhantomData<()>>();

// Container types are not admitted as standalone storage types.
// They are admitted only as reachable fields of other types. So they are all owned.

// Vec
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Vec<T> {
    const SCHEMA: &'static StorageSchema = &StorageSchema::List(T::SCHEMA);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

const _: () = assert_admitted::<Vec<u8>>();

impl<T: Orderable> Orderable for Vec<T> {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Seq(T::ORDER_SCHEMA);
}

impl<T: ArchivedOrd> ArchivedOrd for Vec<T> {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>, // &ArchivedVec<Archived<T>>
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        let (mut ai, mut bi) = (a.as_slice().iter(), b.as_slice().iter());
        loop {
            match (ai.next(), bi.next()) {
                (Some(x), Some(y)) => match <T as ArchivedOrd>::cmp_archived_field(x, y) {
                    ::core::cmp::Ordering::Equal => {}
                    ord => return ord,
                },
                (None, None) => return ::core::cmp::Ordering::Equal,
                (None, Some(_)) => return ::core::cmp::Ordering::Less,
                (Some(_), None) => return ::core::cmp::Ordering::Greater,
            }
        }
    }
}

// Option
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Option<T> {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Optional(T::SCHEMA);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

const _: () = assert_admitted::<Option<u8>>();

impl<T: Orderable> Orderable for Option<T> {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Optional(T::ORDER_SCHEMA);
}

impl<T: ArchivedOrd> ArchivedOrd for Option<T> {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        match (a.as_ref(), b.as_ref()) {
            (None, None) => ::core::cmp::Ordering::Equal,
            (None, Some(_)) => ::core::cmp::Ordering::Less,
            (Some(_), None) => ::core::cmp::Ordering::Greater,
            (Some(x), Some(y)) => <T as ArchivedOrd>::cmp_archived_field(x, y),
        }
    }
}
