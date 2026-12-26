//! Holobase - Native logical types
//! =================================
//!
//! Defines root codecs, schemas, placement proofs, and archived comparison for
//! the supported standard-library types.
//!
//! Two root codecs live here. A leaf writes its own bytes directly, and a
//! container writes its elements' bytes into a `frame`. Neither uses rkyv for
//! its root encoding; rkyv appears at the root only for a `#[holobase]` record,
//! whose fields have no meaning apart from their archived layout. Every type
//! here is still archived when it appears as a field, so each carries a second
//! comparator for that form, and the two must order values identically.
//!
//! Each module documents what its type needs that the others do not.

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
