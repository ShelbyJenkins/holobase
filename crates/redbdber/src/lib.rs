pub mod api;
pub mod database;
pub mod logical;

extern crate self as redbdber;

pub use redbdber_derive::redbdber;
pub use rkyv;

pub type Rkyv<T> = logical::encoded::Encoded<T, logical::encoding::rkyv::RkyvCodec>;
pub type Native<T> = T;

#[doc(hidden)]
pub mod __private {
    pub use crate::logical::{
        CodecError, ValueCodec,
        encoding::{
            native::NativeCodec,
            newtype::NativeNewtype,
            rkyv::{RkyvAdmitted, RkyvKey, assert_root_align_1},
        },
    };
}
