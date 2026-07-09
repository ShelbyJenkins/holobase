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

                fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
                    const { assert_admitted::<Self>() };
                    let bytes: Self::Bytes<'_> = (*value).to_le_bytes();

                    Ok(bytes)
                }

                fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
                    const { assert_admitted::<Self>() };
                    let array: Self::Bytes<'_> = bytes.try_into().map_err(|_| {
                        CodecError::new(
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

                fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
                    Ok(view)
                }
            }

            unsafe impl RkyvAdmitted for $t {
                const SCHEMA: &'static StorageSchema =
                    &StorageSchema::Leaf(stringify!($t));

                const STRUCTURE_CHECK: () = {};
            }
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

            impl ArchivedFieldOrd for $t {
                fn cmp_archived_field(
                    a: &::rkyv::Archived<Self>,
                    b: &::rkyv::Archived<Self>,
                ) -> ::core::cmp::Ordering {
                    a.cmp(b)
                }
            }

            impl RootOrderable for $t {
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

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        <str as Storable>::bytes(value.as_str())
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        <str as Storable>::view(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        <str as Storable>::to_owned(view)
    }
}

unsafe impl RkyvAdmitted for String {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("string");

    const STRUCTURE_CHECK: () = {};
}

impl Orderable for String {
    const ORDER_SCHEMA: &'static OrderSchema = <str as Orderable>::ORDER_SCHEMA;
}

impl RootOrderable for String {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        <str as RootOrderable>::cmp_view(a, b)
    }
}

impl ArchivedFieldOrd for String {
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

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        ::core::str::from_utf8(bytes)
            .map_err(|error| CodecError::new(CodecPhase::View, error.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(view.to_owned())
    }
}

impl Orderable for str {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Leaf("str");
}

impl RootOrderable for str {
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

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        Ok([u8::from(*value)])
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        match bytes {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(CodecError::new(
                CodecPhase::View,
                format!("invalid bool byte pattern: {bytes:?}"),
            )),
        }
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(view)
    }
}

unsafe impl RkyvAdmitted for bool {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("bool");

    const STRUCTURE_CHECK: () = {};
}

impl Orderable for bool {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Leaf("bool");
}

impl ArchivedFieldOrd for bool {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        a.cmp(b)
    }
}

impl RootOrderable for bool {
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

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        let [b0, b1, b2, _] = u32::from(*value).to_le_bytes();
        Ok([b0, b1, b2])
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        let array: [u8; 3] = bytes.try_into().map_err(|_| {
            CodecError::new(
                CodecPhase::View,
                format!("expected 3 bytes, got {}", bytes.len()),
            )
        })?;

        let code = u32::from_le_bytes([array[0], array[1], array[2], 0]);

        char::from_u32(code).ok_or_else(|| {
            CodecError::new(
                CodecPhase::View,
                format!("invalid Unicode scalar value: {code:#x}"),
            )
        })
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(view)
    }
}

unsafe impl RkyvAdmitted for char {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("char");

    const STRUCTURE_CHECK: () = {};
}

impl Orderable for char {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Leaf("char");
}

impl ArchivedFieldOrd for char {
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        a.cmp(b)
    }
}

impl RootOrderable for char {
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

    fn bytes(_: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        Ok(&[])
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        if bytes.is_empty() {
            Ok(())
        } else {
            Err(CodecError::new(
                CodecPhase::View,
                format!("expected 0 bytes, got {}", bytes.len()),
            ))
        }
    }

    fn to_owned(_: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(())
    }
}

unsafe impl RkyvAdmitted for () {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("unit");

    const STRUCTURE_CHECK: () = {};
}

impl Orderable for () {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Leaf("unit");
}

impl ArchivedFieldOrd for () {
    fn cmp_archived_field(
        _a: &::rkyv::Archived<Self>,
        _b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        ::core::cmp::Ordering::Equal
    }
}

impl RootOrderable for () {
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

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        bytes.try_into().map_err(|_| {
            CodecError::new(
                CodecPhase::View,
                format!("expected {} bytes, got {}", N, bytes.len()),
            )
        })
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(*view)
    }
}

unsafe impl<T: RkyvAdmitted, const N: usize> RkyvAdmitted for [T; N] {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Array(N as u64, T::SCHEMA);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

impl<T: Orderable, const N: usize> Orderable for [T; N] {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Seq(T::ORDER_SCHEMA);
}

impl<const N: usize> RootOrderable for [u8; N] {
    fn cmp_view(a: &Self::View<'_>, b: &Self::View<'_>) -> ::core::cmp::Ordering {
        a.as_slice().cmp(b.as_slice())
    }
}

impl<T, const N: usize> ArchivedFieldOrd for [T; N]
where
    T: ArchivedFieldOrd,
    ::rkyv::Archived<T>: Sized,
{
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>, // &[Archived<T>; N]
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        for (x, y) in a.iter().zip(b.iter()) {
            match <T as ArchivedFieldOrd>::cmp_archived_field(x, y) {
                ::core::cmp::Ordering::Equal => {}
                ord => return ord,
            }
        }
        ::core::cmp::Ordering::Equal
    }
}

// T is erased on purpose — a marker's identity must not leak into storage id.
unsafe impl<T: ?Sized + 'static> RkyvAdmitted for PhantomData<T> {
    const SCHEMA: &'static StorageSchema = &StorageSchema::Leaf("phantom");

    const STRUCTURE_CHECK: () = ();
}

// Container types are not admitted as standalone storage types.
// They are admitted only as reachable fields of other types. So they are all owned.

// Vec
unsafe impl<T: RkyvAdmitted> RkyvAdmitted for Vec<T> {
    const SCHEMA: &'static StorageSchema = &StorageSchema::List(T::SCHEMA);

    const STRUCTURE_CHECK: () = {
        assert_admitted::<T>();
    };
}

impl<T: Orderable> Orderable for Vec<T> {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Seq(T::ORDER_SCHEMA);
}

impl<T> ArchivedFieldOrd for Vec<T>
where
    T: ArchivedFieldOrd,
    ::rkyv::Archived<T>: Sized,
{
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>, // &ArchivedVec<Archived<T>>
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        let (mut ai, mut bi) = (a.as_slice().iter(), b.as_slice().iter());
        loop {
            match (ai.next(), bi.next()) {
                (Some(x), Some(y)) => match <T as ArchivedFieldOrd>::cmp_archived_field(x, y) {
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

impl<T: Orderable> Orderable for Option<T> {
    const ORDER_SCHEMA: &'static OrderSchema = &OrderSchema::Optional(T::ORDER_SCHEMA);
}

impl<T> ArchivedFieldOrd for Option<T>
where
    T: ArchivedFieldOrd,
    ::rkyv::Archived<T>: Sized,
{
    fn cmp_archived_field(
        a: &::rkyv::Archived<Self>,
        b: &::rkyv::Archived<Self>,
    ) -> ::core::cmp::Ordering {
        match (a.as_ref(), b.as_ref()) {
            (None, None) => ::core::cmp::Ordering::Equal,
            (None, Some(_)) => ::core::cmp::Ordering::Less,
            (Some(_), None) => ::core::cmp::Ordering::Greater,
            (Some(x), Some(y)) => <T as ArchivedFieldOrd>::cmp_archived_field(x, y),
        }
    }
}
