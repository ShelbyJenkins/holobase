//! Encoding layer for serializing records to and from bytes.
//!
//! Multiple encoding formats are supported...
//! but just so I don't have to remember how to change the default in the future.

use serde::{Serialize, de::DeserializeOwned};

#[derive(Debug, thiserror::Error)]
#[error("serialization failed: {0}")]
pub struct EncodeError(String);

impl EncodeError {
    pub fn new(source: impl std::error::Error) -> Self {
        Self(source.to_string())
    }
}

#[derive(Debug, thiserror::Error)]
#[error("deserialization failed: {0}")]
pub struct DecodeError(String);

impl DecodeError {
    pub fn new(source: impl std::error::Error) -> Self {
        Self(source.to_string())
    }
}

pub const CODEC_ID: u64 = active::CODEC_ID;
pub const CODEC_NAME: &str = active::CODEC_NAME;

pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, EncodeError> {
    active::encode(value)
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, DecodeError> {
    active::decode(bytes)
}

#[cfg(all(feature = "postcard", feature = "json"))]
compile_error!(
    "features `postcard` and `json` are mutually exclusive -- enable exactly one encoding"
);

#[cfg(not(any(feature = "postcard", feature = "json")))]
compile_error!("no encoding enabled -- enable exactly one of the `postcard` or `json` features");

#[cfg(any(
    all(feature = "postcard", feature = "json"),
    not(any(feature = "postcard", feature = "json"))
))]
mod active {
    pub const CODEC_ID: u64 = 0;
    pub const CODEC_NAME: &str = "invalid";

    pub fn encode<T: serde::Serialize>(_: &T) -> Result<Vec<u8>, super::EncodeError> {
        unreachable!("exactly one encoding feature must be enabled")
    }

    pub fn decode<T: serde::de::DeserializeOwned>(_: &[u8]) -> Result<T, super::DecodeError> {
        unreachable!("exactly one encoding feature must be enabled")
    }
}

#[cfg(feature = "postcard")]
mod active {
    pub const CODEC_ID: u64 = 1;
    pub const CODEC_NAME: &str = "postcard";

    pub fn encode<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, super::EncodeError> {
        ::postcard::to_stdvec(value).map_err(super::EncodeError::new)
    }

    pub fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, super::DecodeError> {
        ::postcard::from_bytes(bytes).map_err(super::DecodeError::new)
    }
}

#[cfg(feature = "json")]
mod active {
    pub const CODEC_ID: u64 = 2;
    pub const CODEC_NAME: &str = "json";

    pub fn encode<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, super::EncodeError> {
        ::serde_json::to_vec(value).map_err(super::EncodeError::new)
    }

    pub fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, super::DecodeError> {
        ::serde_json::from_slice(bytes).map_err(super::DecodeError::new)
    }
}
