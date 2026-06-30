use super::{CodecError, CodecPhase, KeyCodec, ValueCodec};
use crate::logical::adapter::{LogicalKey, LogicalValue, sealed};
use std::cmp::Ordering;

/// Marks a payload that can be lifted through [`NativeCodec`].
pub trait NativePayload: 'static {}

/// The codec for types that *are* their own byte format (`u64`, `str`, `[u8; N]`).
///
/// Native payloads implement [`ValueCodec`]/[`KeyCodec`] **for this codec** (those
/// per-type impls live outside this module). The two blanket lifts below then make
/// any such payload a [`LogicalValue`]/[`LogicalKey`] automatically — that is
/// what lets `LogicalTable<u64, u64>` work with no per-type spec boilerplate.
///
/// The [`NativePayload`] bound keeps these blanket impls disjoint from
/// codec-tagged [`Encoded`](crate::logical::encoded::Encoded) specs.
pub enum NativeCodec {}

impl<T> sealed::SealedValue for T
where
    T: NativePayload + ?Sized,
    NativeCodec: ValueCodec<T>,
{
}

impl<T> sealed::SealedKey for T
where
    T: NativePayload + ?Sized,
    NativeCodec: KeyCodec<T>,
{
}

impl<T> LogicalValue for T
where
    T: NativePayload + ?Sized,
    NativeCodec: ValueCodec<T>,
{
    type Input = T;
    type Owned = <NativeCodec as ValueCodec<T>>::Owned;
    type View<'a>
        = <NativeCodec as ValueCodec<T>>::View<'a>
    where
        Self: 'a;
    type Bytes<'a>
        = <NativeCodec as ValueCodec<T>>::Bytes<'a>
    where
        Self: 'a;

    fn fixed_width() -> Option<usize> {
        <NativeCodec as ValueCodec<T>>::fixed_width()
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecError> {
        <NativeCodec as ValueCodec<T>>::bytes(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        <NativeCodec as ValueCodec<T>>::view(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        <NativeCodec as ValueCodec<T>>::to_owned(view)
    }
}

impl<T> LogicalKey for T
where
    T: NativePayload + ?Sized,
    NativeCodec: KeyCodec<T>,
{
    fn compare(data1: &[u8], data2: &[u8]) -> Ordering {
        <NativeCodec as KeyCodec<T>>::compare(data1, data2)
    }
}

macro_rules! native_scalar_value {
    ($t:ty) => {
        impl NativePayload for $t {}

        impl ValueCodec<$t> for NativeCodec {
            type Owned = $t;
            type View<'a> = $t;
            type Bytes<'a> = [u8; core::mem::size_of::<$t>()];

            fn fixed_width() -> Option<usize> {
                Some(core::mem::size_of::<$t>())
            }

            fn bytes(value: &$t) -> Result<Self::Bytes<'_>, CodecError> {
                Ok(value.to_le_bytes())
            }

            fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
                let array: [u8; core::mem::size_of::<$t>()] = bytes.try_into().map_err(|_| {
                    CodecError::new(
                        CodecPhase::View,
                        format!(
                            "expected {} bytes, got {}",
                            core::mem::size_of::<$t>(),
                            bytes.len()
                        ),
                    )
                })?;

                Ok(<$t>::from_le_bytes(array))
            }

            fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
                Ok(view)
            }
        }
    };
}

macro_rules! native_scalar_key {
    ($t:ty) => {
        native_scalar_value!($t);

        impl KeyCodec<$t> for NativeCodec {
            fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering {
                let a = <NativeCodec as ValueCodec<$t>>::view(data1)
                    .expect("malformed stored bytes for key");
                let b = <NativeCodec as ValueCodec<$t>>::view(data2)
                    .expect("malformed stored bytes for key");

                a.cmp(&b)
            }
        }
    };
}

native_scalar_key!(u8);
native_scalar_key!(u16);
native_scalar_key!(u32);
native_scalar_key!(u64);
native_scalar_key!(u128);

native_scalar_key!(i8);
native_scalar_key!(i16);
native_scalar_key!(i32);
native_scalar_key!(i64);
native_scalar_key!(i128);

native_scalar_value!(f32);
native_scalar_value!(f64);

impl NativePayload for bool {}

impl ValueCodec<bool> for NativeCodec {
    type Owned = bool;
    type View<'a> = bool;
    type Bytes<'a> = [u8; 1];

    fn fixed_width() -> Option<usize> {
        Some(1)
    }

    fn bytes(value: &bool) -> Result<Self::Bytes<'_>, CodecError> {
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

impl KeyCodec<bool> for NativeCodec {
    fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering {
        let a =
            <NativeCodec as ValueCodec<bool>>::view(data1).expect("malformed stored bytes for key");
        let b =
            <NativeCodec as ValueCodec<bool>>::view(data2).expect("malformed stored bytes for key");

        a.cmp(&b)
    }
}

impl NativePayload for char {}

impl ValueCodec<char> for NativeCodec {
    type Owned = char;
    type View<'a> = char;
    type Bytes<'a> = [u8; 3];

    fn fixed_width() -> Option<usize> {
        Some(3)
    }

    fn bytes(value: &char) -> Result<Self::Bytes<'_>, CodecError> {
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

impl KeyCodec<char> for NativeCodec {
    fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering {
        let a =
            <NativeCodec as ValueCodec<char>>::view(data1).expect("malformed stored bytes for key");
        let b =
            <NativeCodec as ValueCodec<char>>::view(data2).expect("malformed stored bytes for key");

        a.cmp(&b)
    }
}

impl NativePayload for () {}

impl ValueCodec<()> for NativeCodec {
    type Owned = ();
    type View<'a> = ();
    type Bytes<'a> = &'a [u8];

    fn fixed_width() -> Option<usize> {
        Some(0)
    }

    fn bytes(_value: &()) -> Result<Self::Bytes<'_>, CodecError> {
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

    fn to_owned(_view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(())
    }
}

impl KeyCodec<()> for NativeCodec {
    fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering {
        <NativeCodec as ValueCodec<()>>::view(data1).expect("malformed stored bytes for key");
        <NativeCodec as ValueCodec<()>>::view(data2).expect("malformed stored bytes for key");

        core::cmp::Ordering::Equal
    }
}

impl NativePayload for str {}

impl ValueCodec<str> for NativeCodec {
    type Owned = String;
    type View<'a> = &'a str;
    type Bytes<'a> = &'a str;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &str) -> Result<Self::Bytes<'_>, CodecError> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        core::str::from_utf8(bytes)
            .map_err(|error| CodecError::new(CodecPhase::View, error.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(view.to_owned())
    }
}

impl KeyCodec<str> for NativeCodec {
    fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering {
        data1.cmp(data2)
    }
}

impl NativePayload for String {}

impl ValueCodec<String> for NativeCodec {
    type Owned = String;
    type View<'a> = &'a str;
    type Bytes<'a> = &'a str;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &String) -> Result<Self::Bytes<'_>, CodecError> {
        Ok(value.as_str())
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        core::str::from_utf8(bytes)
            .map_err(|error| CodecError::new(CodecPhase::View, error.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(view.to_owned())
    }
}

impl KeyCodec<String> for NativeCodec {
    fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering {
        data1.cmp(data2)
    }
}

impl NativePayload for [u8] {}

impl ValueCodec<[u8]> for NativeCodec {
    type Owned = Vec<u8>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = &'a [u8];

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &[u8]) -> Result<Self::Bytes<'_>, CodecError> {
        Ok(value)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        Ok(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(view.to_vec())
    }
}

impl KeyCodec<[u8]> for NativeCodec {
    fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering {
        data1.cmp(data2)
    }
}

impl NativePayload for Vec<u8> {}

impl ValueCodec<Vec<u8>> for NativeCodec {
    type Owned = Vec<u8>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = &'a [u8];

    fn fixed_width() -> Option<usize> {
        None
    }

    fn bytes(value: &Vec<u8>) -> Result<Self::Bytes<'_>, CodecError> {
        Ok(value.as_slice())
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        Ok(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(view.to_vec())
    }
}

impl KeyCodec<Vec<u8>> for NativeCodec {
    fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering {
        data1.cmp(data2)
    }
}

impl<const N: usize> NativePayload for [u8; N] {}

impl<const N: usize> ValueCodec<[u8; N]> for NativeCodec {
    type Owned = [u8; N];
    type View<'a> = &'a [u8; N];
    type Bytes<'a> = &'a [u8; N];

    fn fixed_width() -> Option<usize> {
        Some(N)
    }

    fn bytes(value: &[u8; N]) -> Result<Self::Bytes<'_>, CodecError> {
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

impl<const N: usize> KeyCodec<[u8; N]> for NativeCodec {
    fn compare(data1: &[u8], data2: &[u8]) -> core::cmp::Ordering {
        let a = <NativeCodec as ValueCodec<[u8; N]>>::view(data1)
            .expect("malformed stored bytes for key");
        let b = <NativeCodec as ValueCodec<[u8; N]>>::view(data2)
            .expect("malformed stored bytes for key");

        a.cmp(b)
    }
}
