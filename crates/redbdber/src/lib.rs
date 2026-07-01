pub mod api;
pub mod database;
pub mod logical;

extern crate self as redbdber;

pub use redbdber_derive::redbdber;
pub use rkyv;
#[cfg(feature = "serde-json")]
pub use {serde, serde_json};

pub type Rkyv<T> = logical::encoded::Encoded<T, logical::encoding::rkyv::RkyvCodec>;
#[cfg(feature = "serde-json")]
pub type Json<T> = logical::encoded::Encoded<T, logical::encoding::serde_json::SerdeJsonCodec>;
pub type Native<T> = T;

#[doc(hidden)]
pub mod __private {
    #[cfg(feature = "serde-json")]
    pub use crate::logical::encoding::serde_json::SerdeJsonCodec;
    pub use crate::logical::{
        CodecError, ValueCodec,
        encoding::{
            native::NativeCodec,
            newtype::NativeNewtype,
            rkyv::{RkyvAdmitted, RkyvKey, assert_root_align_1},
        },
    };
}
