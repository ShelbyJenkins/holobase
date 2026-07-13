//! RedbDber - Ordering modes
//! =========================
//!
//! Defines the comparison and recording interpreters used by ordering programs.

use core::cmp::Ordering;

use super::{
    FieldOrder, compare_archived,
    probe::{Chain, Key, ProbeSide, RecordedField},
    record_order,
    recorded::{Declared, Node, OrderError, RecordedArm, finish_variants},
    shape::{ArchivedOrd, OrderShape, VariantOf, VariantShape},
};
use crate::logical::storable::RkyvAdmitted;

mod sealed {
    pub trait Sealed {}
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Compare;

#[derive(Debug, Clone, Copy, Default)]
pub struct Record;

impl sealed::Sealed for Compare {}
impl sealed::Sealed for Record {}

/// Sealed interpretation selected by the generic ordering program.
///
/// `Compare` contains only archived references and an `Ordering`; `Record`
/// contains only synthetic declarations and a fallible semantic trace.
#[allow(private_bounds)]
pub trait Mode: sealed::Sealed + Sized + 'static {
    #[doc(hidden)]
    type FieldRepr<'a, T>: 'a
    where
        T: RkyvAdmitted + 'a;

    #[doc(hidden)]
    type WholeRepr<'a, K>: 'a
    where
        K: OrderShape + RkyvAdmitted + 'a;

    #[doc(hidden)]
    type ChainRepr;

    #[doc(hidden)]
    type VariantState<'a, K>: 'a
    where
        K: VariantShape + 'a;

    #[doc(hidden)]
    fn field_cmp<'a, T>(
        left: &Self::FieldRepr<'a, T>,
        right: &Self::FieldRepr<'a, T>,
    ) -> Self::ChainRepr
    where
        T: ArchivedOrd + 'a;

    #[doc(hidden)]
    fn field_cmp_with<'a, T, C>(
        left: &Self::FieldRepr<'a, T>,
        right: &Self::FieldRepr<'a, T>,
    ) -> Self::ChainRepr
    where
        T: RkyvAdmitted + 'a,
        C: FieldOrder<T>;

    #[doc(hidden)]
    fn leaf_cmp<'a, K>(
        left: &Self::WholeRepr<'a, K>,
        right: &Self::WholeRepr<'a, K>,
        token: &'static str,
        compare: fn(&::rkyv::Archived<K>, &::rkyv::Archived<K>) -> core::cmp::Ordering,
    ) -> Self::ChainRepr
    where
        K: OrderShape + RkyvAdmitted + 'a;

    #[doc(hidden)]
    fn record_only_leaf(left: ProbeSide, right: ProbeSide, token: &'static str) -> Self::ChainRepr;

    #[doc(hidden)]
    fn sequence_cmp<'a, K, T>(
        left: &Self::WholeRepr<'a, K>,
        right: &Self::WholeRepr<'a, K>,
        project: for<'value> fn(&'value ::rkyv::Archived<K>) -> &'value [::rkyv::Archived<T>],
    ) -> Self::ChainRepr
    where
        K: OrderShape + RkyvAdmitted + 'a,
        T: ArchivedOrd;

    #[doc(hidden)]
    fn optional_cmp<'a, K, T>(
        left: &Self::WholeRepr<'a, K>,
        right: &Self::WholeRepr<'a, K>,
        project: for<'value> fn(&'value ::rkyv::Archived<K>) -> Option<&'value ::rkyv::Archived<T>>,
    ) -> Self::ChainRepr
    where
        K: OrderShape + RkyvAdmitted + 'a,
        T: ArchivedOrd;

    #[doc(hidden)]
    fn chain_equal() -> Self::ChainRepr;

    #[doc(hidden)]
    fn chain_then_with(
        current: Self::ChainRepr,
        next: impl FnOnce() -> Self::ChainRepr,
    ) -> Self::ChainRepr;

    #[doc(hidden)]
    fn chain_reverse(current: Self::ChainRepr) -> Self::ChainRepr;

    #[doc(hidden)]
    fn variants_begin<'a, K>(
        left: Key<'a, Self, K>,
        right: Key<'a, Self, K>,
    ) -> Self::VariantState<'a, K>
    where
        K: VariantShape + 'a;

    #[doc(hidden)]
    fn variants_arm<'a, K, V>(
        state: Self::VariantState<'a, K>,
        arm: fn(V::Payload<'a, Self>, V::Payload<'a, Self>) -> Chain<Self>,
    ) -> Self::VariantState<'a, K>
    where
        K: VariantShape + 'a,
        V: VariantOf<K>;

    #[doc(hidden)]
    fn variants_finish<'a, K>(state: Self::VariantState<'a, K>) -> Self::ChainRepr
    where
        K: VariantShape + 'a;
}

#[doc(hidden)]
pub struct CompareVariants<'a, K>
where
    K: VariantShape + 'a,
{
    left: Key<'a, Compare, K>,
    right: Key<'a, Compare, K>,
    next_rank: usize,
    left_rank: Option<usize>,
    right_rank: Option<usize>,
    payload: Option<Ordering>,
}

#[doc(hidden)]
pub struct RecordVariants {
    initial_error: Option<OrderError>,
    arms: Vec<Result<RecordedArm, OrderError>>,
}

impl Mode for Compare {
    type FieldRepr<'a, T>
        = &'a ::rkyv::Archived<T>
    where
        T: RkyvAdmitted + 'a;

    type WholeRepr<'a, K>
        = &'a ::rkyv::Archived<K>
    where
        K: OrderShape + RkyvAdmitted + 'a;

    type ChainRepr = Ordering;

    type VariantState<'a, K>
        = CompareVariants<'a, K>
    where
        K: VariantShape + 'a;

    fn field_cmp<'a, T>(
        left: &Self::FieldRepr<'a, T>,
        right: &Self::FieldRepr<'a, T>,
    ) -> Self::ChainRepr
    where
        T: ArchivedOrd + 'a,
    {
        compare_archived::<T>(*left, *right)
    }

    fn field_cmp_with<'a, T, C>(
        left: &Self::FieldRepr<'a, T>,
        right: &Self::FieldRepr<'a, T>,
    ) -> Self::ChainRepr
    where
        T: RkyvAdmitted + 'a,
        C: FieldOrder<T>,
    {
        C::cmp(*left, *right)
    }

    fn leaf_cmp<'a, K>(
        left: &Self::WholeRepr<'a, K>,
        right: &Self::WholeRepr<'a, K>,
        token: &'static str,
        compare: fn(&::rkyv::Archived<K>, &::rkyv::Archived<K>) -> core::cmp::Ordering,
    ) -> Self::ChainRepr
    where
        K: OrderShape + RkyvAdmitted + 'a,
    {
        let _ = token;
        compare(*left, *right)
    }

    fn record_only_leaf(left: ProbeSide, right: ProbeSide, token: &'static str) -> Self::ChainRepr {
        let _ = (left, right, token);
        panic!("a record-only ordering probe cannot be interpreted in Compare mode")
    }

    fn sequence_cmp<'a, K, T>(
        left: &Self::WholeRepr<'a, K>,
        right: &Self::WholeRepr<'a, K>,
        project: for<'value> fn(&'value ::rkyv::Archived<K>) -> &'value [::rkyv::Archived<T>],
    ) -> Self::ChainRepr
    where
        K: OrderShape + RkyvAdmitted + 'a,
        T: ArchivedOrd,
    {
        let (mut left, mut right) = (project(*left).iter(), project(*right).iter());

        loop {
            match (left.next(), right.next()) {
                (Some(left), Some(right)) => match compare_archived::<T>(left, right) {
                    Ordering::Equal => {}
                    ordering => return ordering,
                },
                (None, None) => return Ordering::Equal,
                (None, Some(_)) => return Ordering::Less,
                (Some(_), None) => return Ordering::Greater,
            }
        }
    }

    fn optional_cmp<'a, K, T>(
        left: &Self::WholeRepr<'a, K>,
        right: &Self::WholeRepr<'a, K>,
        project: for<'value> fn(&'value ::rkyv::Archived<K>) -> Option<&'value ::rkyv::Archived<T>>,
    ) -> Self::ChainRepr
    where
        K: OrderShape + RkyvAdmitted + 'a,
        T: ArchivedOrd,
    {
        match (project(*left), project(*right)) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some(left), Some(right)) => compare_archived::<T>(left, right),
        }
    }

    fn chain_equal() -> Self::ChainRepr {
        Ordering::Equal
    }

    fn chain_then_with(
        current: Self::ChainRepr,
        next: impl FnOnce() -> Self::ChainRepr,
    ) -> Self::ChainRepr {
        current.then_with(next)
    }

    fn chain_reverse(current: Self::ChainRepr) -> Self::ChainRepr {
        current.reverse()
    }

    fn variants_begin<'a, K>(
        left: Key<'a, Self, K>,
        right: Key<'a, Self, K>,
    ) -> Self::VariantState<'a, K>
    where
        K: VariantShape + 'a,
    {
        CompareVariants {
            left,
            right,
            next_rank: 0,
            left_rank: None,
            right_rank: None,
            payload: None,
        }
    }

    fn variants_arm<'a, K, V>(
        mut state: Self::VariantState<'a, K>,
        arm: fn(V::Payload<'a, Self>, V::Payload<'a, Self>) -> Chain<Self>,
    ) -> Self::VariantState<'a, K>
    where
        K: VariantShape + 'a,
        V: VariantOf<K>,
    {
        let left = V::project(&state.left);
        let right = V::project(&state.right);

        match (left, right) {
            (Some(left), Some(right)) => {
                if state.left_rank.is_some() || state.right_rank.is_some() {
                    panic!(
                        "variant `{}` appears more than once in the ordering program",
                        V::NAME
                    );
                }
                state.left_rank = Some(state.next_rank);
                state.right_rank = Some(state.next_rank);
                state.payload = Some(arm(left, right).into_ordering());
            }
            (Some(_), None) => {
                if state.left_rank.replace(state.next_rank).is_some() {
                    panic!(
                        "variant `{}` appears more than once in the ordering program",
                        V::NAME
                    );
                }
            }
            (None, Some(_)) => {
                if state.right_rank.replace(state.next_rank).is_some() {
                    panic!(
                        "variant `{}` appears more than once in the ordering program",
                        V::NAME
                    );
                }
            }
            (None, None) => {}
        }

        state.next_rank += 1;
        state
    }

    fn variants_finish<'a, K>(state: Self::VariantState<'a, K>) -> Self::ChainRepr
    where
        K: VariantShape + 'a,
    {
        let left_rank = state
            .left_rank
            .unwrap_or_else(|| panic!("left enum value has no ordering arm"));
        let right_rank = state
            .right_rank
            .unwrap_or_else(|| panic!("right enum value has no ordering arm"));

        left_rank.cmp(&right_rank).then_with(|| {
            state
                .payload
                .unwrap_or_else(|| panic!("equal enum ranks did not produce a payload comparison"))
        })
    }
}

impl Mode for Record {
    type FieldRepr<'a, T>
        = RecordedField
    where
        T: RkyvAdmitted + 'a;

    type WholeRepr<'a, K>
        = ProbeSide
    where
        K: OrderShape + RkyvAdmitted + 'a;

    type ChainRepr = Result<Node, OrderError>;

    type VariantState<'a, K>
        = RecordVariants
    where
        K: VariantShape + 'a;

    fn field_cmp<'a, T>(
        left: &Self::FieldRepr<'a, T>,
        right: &Self::FieldRepr<'a, T>,
    ) -> Self::ChainRepr
    where
        T: ArchivedOrd + 'a,
    {
        validate_field_pair(*left, *right)?;
        let child = record_order::<T>()
            .map_err(|error| error.at(left.declared.label()))?
            .into_node();
        Ok(Node::field(left.declared, child))
    }

    fn field_cmp_with<'a, T, C>(
        left: &Self::FieldRepr<'a, T>,
        right: &Self::FieldRepr<'a, T>,
    ) -> Self::ChainRepr
    where
        T: RkyvAdmitted + 'a,
        C: FieldOrder<T>,
    {
        validate_field_pair(*left, *right)?;
        Ok(Node::field(left.declared, Node::Named(C::NAME)))
    }

    fn leaf_cmp<'a, K>(
        left: &Self::WholeRepr<'a, K>,
        right: &Self::WholeRepr<'a, K>,
        token: &'static str,
        compare: fn(&::rkyv::Archived<K>, &::rkyv::Archived<K>) -> core::cmp::Ordering,
    ) -> Self::ChainRepr
    where
        K: OrderShape + RkyvAdmitted + 'a,
    {
        let _ = compare;
        validate_probe_pair(*left, *right)?;
        Ok(Node::Leaf(token))
    }

    fn record_only_leaf(left: ProbeSide, right: ProbeSide, token: &'static str) -> Self::ChainRepr {
        validate_probe_pair(left, right)?;
        Ok(Node::Leaf(token))
    }

    fn sequence_cmp<'a, K, T>(
        left: &Self::WholeRepr<'a, K>,
        right: &Self::WholeRepr<'a, K>,
        project: for<'value> fn(&'value ::rkyv::Archived<K>) -> &'value [::rkyv::Archived<T>],
    ) -> Self::ChainRepr
    where
        K: OrderShape + RkyvAdmitted + 'a,
        T: ArchivedOrd,
    {
        let _ = project;
        validate_probe_pair(*left, *right)?;
        let child = record_order::<T>()
            .map_err(|error| error.at("sequence element"))?
            .into_node();
        Ok(Node::Seq(Box::new(child)))
    }

    fn optional_cmp<'a, K, T>(
        left: &Self::WholeRepr<'a, K>,
        right: &Self::WholeRepr<'a, K>,
        project: for<'value> fn(&'value ::rkyv::Archived<K>) -> Option<&'value ::rkyv::Archived<T>>,
    ) -> Self::ChainRepr
    where
        K: OrderShape + RkyvAdmitted + 'a,
        T: ArchivedOrd,
    {
        let _ = project;
        validate_probe_pair(*left, *right)?;
        let child = record_order::<T>()
            .map_err(|error| error.at("optional payload"))?
            .into_node();
        Ok(Node::Optional(Box::new(child)))
    }

    fn chain_equal() -> Self::ChainRepr {
        Ok(Node::Empty)
    }

    fn chain_then_with(
        current: Self::ChainRepr,
        next: impl FnOnce() -> Self::ChainRepr,
    ) -> Self::ChainRepr {
        let next = next();
        match (current, next) {
            (Ok(current), Ok(next)) => Ok(Node::append(current, next)),
            (Err(error), _) | (_, Err(error)) => Err(error),
        }
    }

    fn chain_reverse(current: Self::ChainRepr) -> Self::ChainRepr {
        current.map(Node::reversed)
    }

    fn variants_begin<'a, K>(
        left: Key<'a, Self, K>,
        right: Key<'a, Self, K>,
    ) -> Self::VariantState<'a, K>
    where
        K: VariantShape + 'a,
    {
        RecordVariants {
            initial_error: validate_probe_pair(K::record_side(&left), K::record_side(&right)).err(),
            arms: Vec::new(),
        }
    }

    fn variants_arm<'a, K, V>(
        mut state: Self::VariantState<'a, K>,
        arm: fn(V::Payload<'a, Self>, V::Payload<'a, Self>) -> Chain<Self>,
    ) -> Self::VariantState<'a, K>
    where
        K: VariantShape + 'a,
        V: VariantOf<K>,
    {
        let left = V::probe(ProbeSide::Left);
        let right = V::probe(ProbeSide::Right);
        state.arms.push(
            arm(left, right)
                .into_recorded()
                .map(|order| RecordedArm {
                    name: V::NAME,
                    order,
                })
                .map_err(|error| error.at(format!("variant `{}`", V::NAME))),
        );
        state
    }

    fn variants_finish<'a, K>(state: Self::VariantState<'a, K>) -> Self::ChainRepr
    where
        K: VariantShape + 'a,
    {
        let RecordVariants {
            initial_error,
            arms: recorded_arms,
        } = state;

        if let Some(error) = initial_error {
            return Err(error);
        }

        let mut arms = Vec::with_capacity(recorded_arms.len());
        for arm in recorded_arms {
            arms.push(arm?);
        }

        let Declared::Variants(declared) = K::DECLARED else {
            return Err(OrderError::wrong_shape(
                "an enum declaration",
                "a non-enum declaration",
            ));
        };

        finish_variants(declared, arms)
    }
}

fn validate_probe_pair(left: ProbeSide, right: ProbeSide) -> Result<(), OrderError> {
    if left == ProbeSide::Left && right == ProbeSide::Right {
        Ok(())
    } else {
        Err(OrderError::wrong_sides())
    }
}

fn validate_field_pair(left: RecordedField, right: RecordedField) -> Result<(), OrderError> {
    validate_probe_pair(left.side, right.side)?;

    if left.declared != right.declared {
        return Err(OrderError::mismatched_fields(left.declared, right.declared));
    }

    Ok(())
}
