//! RedbDber - Ordering shapes
//! ==========================
//!
//! Defines hidden traits supplied by generated keys and the runtime floor so
//! ordering programs can be interpreted without exposing probe layout.

use super::{Compare, Key, Mode, Record, probe::ProbeSide, recorded::Declared};
use crate::logical::{orderable::Orderable, storable::RkyvAdmitted};

/// Hidden shape supplied by the runtime floor or by `#[redbdber::key]`.
///
/// The associated probe is mode-dependent, but its layout remains an
/// implementation detail of the runtime floor or generated key. `DECLARED` is
/// used only to validate the semantic trace recorded from `Orderable::cmp`.
#[doc(hidden)]
pub trait OrderShape: 'static {
    type Probe<'a, M: Mode>: 'a
    where
        Self: 'a;

    const DECLARED: Declared;

    fn record_probe(side: ProbeSide) -> Self::Probe<'static, Record>;
}

/// Archived-position capability for the interpreted ordering path.
///
/// This is deliberately doc-hidden and is implemented only by the runtime
/// floor and the key macro. Its method constructs a typed comparison probe from
/// an archived value; comparison itself remains in `Orderable::cmp` so the same
/// program can be interpreted by comparison and recording modes.
#[doc(hidden)]
pub trait ArchivedOrd: Orderable + RkyvAdmitted {
    fn compare_probe<'a>(value: &'a ::rkyv::Archived<Self>) -> Key<'a, Compare, Self>;
}

/// Enum shape used by `Chain::by_variants`.
#[doc(hidden)]
pub trait VariantShape: OrderShape + RkyvAdmitted {
    /// Returns the synthetic side carried by a record-mode enum probe. This is
    /// how recording rejects `by_variants(right, left)` without exposing the
    /// enum's private whole-value field to a specification program.
    fn record_side<'a>(key: &Key<'a, Record, Self>) -> ProbeSide;
}

/// Projection implemented once per enum variant token by the key macro or by
/// the audited runtime floor.
#[doc(hidden)]
pub trait VariantOf<K: VariantShape> {
    const NAME: &'static str;

    type Payload<'a, M: Mode>: 'a
    where
        K: 'a;

    fn project<'a>(key: &Key<'a, Compare, K>) -> Option<Self::Payload<'a, Compare>>;

    fn probe<'a>(side: ProbeSide) -> Self::Payload<'a, Record>;
}
