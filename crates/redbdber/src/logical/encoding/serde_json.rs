//! RedbDber - Serde JSON Encoding
//! ==============================
//!
//! JSON codec support for encoded logical values and keys.

use super::{CodecError, CodecPhase, KeyCodec, ValueCodec};
use std::cmp::Ordering;

pub enum SerdeJsonCodec {}

impl<T> ValueCodec<T> for SerdeJsonCodec
where
    T: serde::Serialize + serde::de::DeserializeOwned + Sized + 'static,
{
    type Owned = T;

    type View<'a>
        = T
    where
        T: 'a;

    type Bytes<'a>
        = Vec<u8>
    where
        T: 'a;

    fn bytes(value: &T) -> Result<Self::Bytes<'_>, CodecError> {
        crate::serde_json::to_vec(value)
            .map_err(|error| CodecError::new(CodecPhase::Bytes, error.to_string()))
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecError> {
        crate::serde_json::from_slice(bytes)
            .map_err(|error| CodecError::new(CodecPhase::View, error.to_string()))
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecError> {
        Ok(view)
    }
}

impl<T> KeyCodec<T> for SerdeJsonCodec
where
    T: serde::Serialize + serde::de::DeserializeOwned + Ord + Sized + 'static,
{
    fn compare(data1: &[u8], data2: &[u8]) -> Ordering {
        let a: T = crate::serde_json::from_slice(data1).expect("serde-json key deserialize lhs");
        let b: T = crate::serde_json::from_slice(data2).expect("serde-json key deserialize rhs");

        a.cmp(&b)
    }
}
