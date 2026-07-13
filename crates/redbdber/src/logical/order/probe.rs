//! RedbDber - Ordering probes
//! ==========================
//!
//! Defines typed handles for fields, whole keys, comparison chains, and enum
//! variant dispatch.

use core::marker::PhantomData;

use super::{
    FieldOrder,
    mode::{Compare, Mode, Record},
    shape::{ArchivedOrd, OrderShape, VariantOf, VariantShape},
};
use crate::logical::storable::RkyvAdmitted;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum ProbeSide {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum FieldKind {
    Named(&'static str),
    Positional(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct FieldDecl {
    pub index: usize,
    pub kind: FieldKind,
}

impl FieldDecl {
    pub const fn named(index: usize, name: &'static str) -> Self {
        Self {
            index,
            kind: FieldKind::Named(name),
        }
    }

    pub const fn positional(index: usize) -> Self {
        Self {
            index,
            kind: FieldKind::Positional(index),
        }
    }

    pub(crate) fn label(self) -> String {
        match self.kind {
            FieldKind::Named(name) => format!("field `{name}`"),
            FieldKind::Positional(index) => format!("field #{index}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub struct RecordedField {
    pub side: ProbeSide,
    pub declared: FieldDecl,
}

pub type Key<'a, M: Mode, K: OrderShape + ?Sized + 'a> = <K as OrderShape>::Probe<'a, M>;

/// Mode-dependent handle to the complete archived key. Generated probes keep
/// this field private; variant projection and the future whole-key escape use
/// it without adding archived data to `Record` probes.
#[doc(hidden)]
pub struct Whole<'a, M, K>
where
    M: Mode,
    K: OrderShape + RkyvAdmitted + 'a,
{
    repr: M::WholeRepr<'a, K>,
}

impl<'a, K> Whole<'a, Compare, K>
where
    K: OrderShape + RkyvAdmitted + 'a,
{
    pub fn from_archived(value: &'a ::rkyv::Archived<K>) -> Self {
        Self { repr: value }
    }

    pub fn archived(&self) -> &'a ::rkyv::Archived<K> {
        self.repr
    }
}

impl<'a, K> Whole<'a, Record, K>
where
    K: OrderShape + RkyvAdmitted + 'a,
{
    pub fn from_side(side: ProbeSide) -> Self {
        Self { repr: side }
    }

    pub fn side(&self) -> ProbeSide {
        self.repr
    }
}

impl<'a, M, K> Whole<'a, M, K>
where
    M: Mode,
    K: OrderShape + RkyvAdmitted + 'a,
{
    pub(crate) fn cmp_leaf(
        &self,
        other: &Self,
        token: &'static str,
        compare: fn(&::rkyv::Archived<K>, &::rkyv::Archived<K>) -> core::cmp::Ordering,
    ) -> Chain<M> {
        Chain::from_repr(M::leaf_cmp::<K>(&self.repr, &other.repr, token, compare))
    }

    pub(crate) fn cmp_sequence<T>(
        &self,
        other: &Self,
        project: for<'value> fn(&'value ::rkyv::Archived<K>) -> &'value [::rkyv::Archived<T>],
    ) -> Chain<M>
    where
        T: ArchivedOrd,
    {
        Chain::from_repr(M::sequence_cmp::<K, T>(&self.repr, &other.repr, project))
    }

    pub(crate) fn cmp_optional<T>(
        &self,
        other: &Self,
        project: for<'value> fn(&'value ::rkyv::Archived<K>) -> Option<&'value ::rkyv::Archived<T>>,
    ) -> Chain<M>
    where
        T: ArchivedOrd,
    {
        Chain::from_repr(M::optional_cmp::<K, T>(&self.repr, &other.repr, project))
    }
}

/// Synthetic probe used by an orderable unsized leaf whose archived comparison
/// path is intentionally unavailable, currently `str`.
#[doc(hidden)]
pub struct RecordOnlyLeaf<M: Mode> {
    side: ProbeSide,
    marker: PhantomData<fn() -> M>,
}

impl RecordOnlyLeaf<Record> {
    pub(crate) fn from_side(side: ProbeSide) -> Self {
        Self {
            side,
            marker: PhantomData,
        }
    }
}

impl<M: Mode> RecordOnlyLeaf<M> {
    pub(crate) fn cmp(&self, other: &Self, token: &'static str) -> Chain<M> {
        Chain::from_repr(M::record_only_leaf(self.side, other.side, token))
    }
}

/// One generated key field under an interpretation mode.
///
/// `Slot` is a macro-generated per-field marker. It makes cross-field
/// comparisons a type error even when the two source fields share a Rust type.
pub struct Field<'a, M, T, Slot>
where
    M: Mode,
    T: RkyvAdmitted + 'a,
{
    pub(crate) repr: M::FieldRepr<'a, T>,
    marker: PhantomData<fn() -> Slot>,
}

impl<'a, T, Slot> Field<'a, Compare, T, Slot>
where
    T: RkyvAdmitted + 'a,
{
    #[doc(hidden)]
    pub fn from_archived(value: &'a ::rkyv::Archived<T>) -> Self {
        Self {
            repr: value,
            marker: PhantomData,
        }
    }
}

impl<'a, T, Slot> Field<'a, Record, T, Slot>
where
    T: RkyvAdmitted + 'a,
{
    #[doc(hidden)]
    pub fn record_named(side: ProbeSide, index: usize, name: &'static str) -> Self {
        Self {
            repr: RecordedField {
                side,
                declared: FieldDecl::named(index, name),
            },
            marker: PhantomData,
        }
    }

    #[doc(hidden)]
    pub fn record_positional(side: ProbeSide, index: usize) -> Self {
        Self {
            repr: RecordedField {
                side,
                declared: FieldDecl::positional(index),
            },
            marker: PhantomData,
        }
    }
}

impl<'a, M, T, Slot> Field<'a, M, T, Slot>
where
    M: Mode,
    T: ArchivedOrd + 'a,
{
    pub fn cmp(&self, other: &Self) -> Chain<M> {
        Chain::from_repr(M::field_cmp::<T>(&self.repr, &other.repr))
    }
}

impl<'a, M, T, Slot> Field<'a, M, T, Slot>
where
    M: Mode,
    T: RkyvAdmitted + 'a,
{
    pub fn cmp_with<C>(&self, other: &Self) -> Chain<M>
    where
        C: FieldOrder<T>,
    {
        Chain::from_repr(M::field_cmp_with::<T, C>(&self.repr, &other.repr))
    }
}

/// Opaque result of an interpreted comparison step.
#[must_use]
pub struct Chain<M: Mode> {
    pub(crate) repr: M::ChainRepr,
}

impl<M: Mode> Chain<M> {
    pub(crate) fn from_repr(repr: M::ChainRepr) -> Self {
        Self { repr }
    }

    pub fn equal() -> Self {
        Self::from_repr(M::chain_equal())
    }

    pub fn then_with(self, next: impl FnOnce() -> Self) -> Self {
        Self::from_repr(M::chain_then_with(self.repr, || next().repr))
    }

    pub fn reverse(self) -> Self {
        Self::from_repr(M::chain_reverse(self.repr))
    }

    pub fn by_variants<'a, K>(left: Key<'a, M, K>, right: Key<'a, M, K>) -> VariantBuilder<'a, M, K>
    where
        K: VariantShape + 'a,
    {
        VariantBuilder {
            state: M::variants_begin(left, right),
        }
    }
}

impl Chain<Compare> {
    pub(crate) fn into_ordering(self) -> core::cmp::Ordering {
        self.repr
    }
}

impl Chain<Record> {
    pub(crate) fn into_recorded(self) -> Result<super::recorded::Node, super::OrderError> {
        self.repr
    }
}

#[must_use]
pub struct VariantBuilder<'a, M, K>
where
    M: Mode,
    K: VariantShape + 'a,
{
    state: M::VariantState<'a, K>,
}

impl<'a, M, K> VariantBuilder<'a, M, K>
where
    M: Mode,
    K: VariantShape + 'a,
{
    pub fn arm<V>(self, arm: fn(V::Payload<'a, M>, V::Payload<'a, M>) -> Chain<M>) -> Self
    where
        V: VariantOf<K>,
    {
        Self {
            state: M::variants_arm::<K, V>(self.state, arm),
        }
    }

    pub fn finish(self) -> Chain<M> {
        Chain::from_repr(M::variants_finish::<K>(self.state))
    }
}
