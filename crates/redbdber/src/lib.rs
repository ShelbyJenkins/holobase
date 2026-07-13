// Let macro-emitted `::redbdber::...` paths resolve inside this crate too
// (e.g. in tests), not only in downstream crates.
extern crate self as redbdber;

pub use redbdber_derive::{RkyvAdmitted, key, value};

pub mod logical;

/// Re-exports for macro-emitted code. Not public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::logical::{ArchivedOrd, OrderField, OrderSchema, OrderTupleField, OrderVariant};
    pub use ::rkyv;
}
