//! Holobase - Native logical types
//! =================================
//!
//! Storage and ordering for the supported standard-library types.
//!
//! As a key or an index key, a type has the encoding that its module describes.
//! Inside a struct or an enum, rkyv stores it instead. Each type therefore has
//! two comparisons, which must give the same order.

use self::frame::Frame;
use super::{
    __private::{Damaged, RkyvAdmitted, StoredPart, assert_storable},
    *,
};

mod frame;

mod array;
mod boolean;
mod boxed;
mod character;
mod nonzero;
mod number;
mod option;
mod phantom;
mod result;
mod string;
mod tuple;
mod unit;
mod vector;
