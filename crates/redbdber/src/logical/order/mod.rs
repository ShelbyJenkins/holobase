//! RedbDber - Logical order
//! =========================
//!
//! Defines interpreted key ordering machinery. The same comparison program can
//! run against archived values for comparison or against synthetic probes to
//! record persistent ordering identity.

mod mode;
mod probe;
mod recorded;
mod shape;

pub use mode::{Compare, Mode, Record};
pub use probe::{Chain, Field, Key, VariantBuilder, Whole};
pub use recorded::{OrderError, RecordedOrder};

use crate::logical::{orderable::Orderable, storable::RkyvAdmitted};

/// Named escape for an ordering policy whose semantics cannot be recovered by
/// the structural comparison vocabulary.
///
/// Implementors promise both that `Equal` is returned only for identical
/// archived encodings and that `NAME` changes whenever comparison semantics
/// change. Names must be non-empty and must not contain ordering-grammar or
/// brace characters; recording validates that contract before rendering an ID.
pub trait FieldOrder<T: RkyvAdmitted> {
    const NAME: &'static str;

    fn cmp(left: &::rkyv::Archived<T>, right: &::rkyv::Archived<T>) -> core::cmp::Ordering;
}

#[doc(hidden)]
pub fn compare_archived<'a, T>(
    left: &'a ::rkyv::Archived<T>,
    right: &'a ::rkyv::Archived<T>,
) -> core::cmp::Ordering
where
    T: Orderable + shape::ArchivedOrd,
{
    let left = <T as shape::ArchivedOrd>::compare_probe(left);
    let right = <T as shape::ArchivedOrd>::compare_probe(right);
    <T as Orderable>::cmp::<Compare>(left, right).into_ordering()
}

#[doc(hidden)]
pub fn record_order<T>() -> Result<RecordedOrder, OrderError>
where
    T: Orderable + ?Sized,
{
    let left = <T as shape::OrderShape>::record_probe(probe::ProbeSide::Left);
    let right = <T as shape::OrderShape>::record_probe(probe::ProbeSide::Right);
    let type_name = core::any::type_name::<T>();
    let node = <T as Orderable>::cmp::<Record>(left, right)
        .into_recorded()
        .map_err(|error| error.at(type_name))?
        .normalize_for(<T as shape::OrderShape>::DECLARED)
        .map_err(|error| error.at(type_name))?;
    Ok(RecordedOrder::new(node))
}

/// Records and validates a key ordering without opening a database.
///
/// Intended for unit tests and CI so coverage, variant totality, and identity
/// grammar failures are reported before redb asks for a key type name.
pub fn validate_order<T>() -> Result<(), OrderError>
where
    T: Orderable + ?Sized,
{
    record_order::<T>().map(|_| ())
}

#[doc(hidden)]
pub mod __private {
    pub use super::{
        Chain, Compare, Field, Key, Mode, Record, Whole, compare_archived,
        mode::{CompareVariants, RecordVariants},
        probe::{FieldDecl, FieldKind, ProbeSide, RecordOnlyLeaf, RecordedField},
        record_order,
        recorded::{
            Declared, DeclaredPayload, DeclaredVariant, FieldEntry, Node, TupleEntry, VariantEntry,
        },
        shape::{ArchivedOrd, OrderShape, VariantOf, VariantShape},
    };
}
