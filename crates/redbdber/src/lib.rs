// Let macro-emitted `::redbdber::...` paths resolve inside this crate too
// (e.g. in tests), not only in downstream crates.
extern crate self as redbdber;

pub use redbdber_derive::{RkyvAdmitted, key, value};

pub mod logical;

/// Re-exports for macro-emitted code. Not public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::logical::order::__private::{
        ArchivedOrd, Chain, Compare, Declared, DeclaredPayload, DeclaredVariant, Field, FieldDecl,
        FieldKind, Key, Mode, OrderShape, ProbeSide, Record, RecordOnlyLeaf, VariantOf,
        VariantShape, Whole, compare_archived, record_order,
    };
    pub use ::rkyv;
}
