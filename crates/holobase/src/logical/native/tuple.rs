//! Holobase - Native tuple logical types
//! ========================================
//!
//! Implements schemas, storage, and ordering for tuples through arity twelve.
//!
//! The compound key: `(u64, String)` orders by its first element and then its
//! second, which is what a two-part key is for. Arity is bounded at twelve
//! because each one is a separate implementation, and a key wanting more than
//! twelve parts wants a record, which can name them.
//!
//! Elements are heterogeneous, so the frame rule applies per element rather
//! than to the tuple: a `u64` sits bare beside a length-prefixed `String`, and
//! the tuple is fixed-width only when every element is.
//!
//! A tuple has no payload marker. Every element participates in comparison, so
//! every element must be [`Ordered`] for the tuple to be, and a tuple cannot
//! carry data along that comparison ignores. A record is the type that can.

use super::*;

macro_rules! native_tuple {
    ($(($archived:ident; $($element:ident : $field:tt),+)),+ $(,)?) => {
        $(
            impl<$($element),+> Sealed for ($($element,)+) {}

            impl<$($element: Storable),+> RkyvAdmitted for ($($element,)+)
            where
                Self: ::rkyv::Archive<Archived = ::rkyv::tuple::$archived<$(::rkyv::Archived<$element>),+>>,
            {
                const STRUCTURE_CHECK: () = {
                    $(assert_storable::<$element>();)+
                };
            }

            impl<$($element: Storable),+> Storable for ($($element,)+)
            where
                Self: ::rkyv::Archive<
                    Archived = ::rkyv::tuple::$archived<
                        $(::rkyv::Archived<$element>),+
                    >,
                >,
            {
                const SCHEMA: &'static Schema = &Schema::Tuple(&[$($element::SCHEMA),+]);
                const FIXED_WIDTH: Option<usize> = {
                    let mut total = Some(0);
                    $(
                        total = match (total, $element::FIXED_WIDTH) {
                            (Some(total), Some(width)) => Some(total + width),
                            _ => None,
                        };
                    )+

                    total
                };
                type Input = Self;
                type Owned = ($($element::Owned,)+);
                type View<'a> = &'a [u8];
                type Bytes<'a> = Vec<u8>;

                fn as_input(&self) -> &Self::Input {
                    self
                }

                fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
                    const {
                        assert_storable::<Self>();
                    }

                    let mut output = Vec::new();
                    $(frame::push::<$element>(value.$field.as_input(), &mut output)?;)+

                    Ok(output)
                }

                fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
                    let mut frame = Frame::new(bytes);
                    $(frame.take::<$element>()?;)+
                    frame.finish()?;

                    Ok(bytes)
                }

                fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
                    let mut frame = Frame::new(view);

                    Ok(($(
                        $element::to_owned($element::view(frame.take::<$element>()?)?)?,
                    )+))
                }
            }

            // A tuple has no payload marker, so every element participates and
            // every element has to carry its own order.
            impl<$($element: Orderable),+> Orderable for ($($element,)+)
            where
                Self: ::rkyv::Archive<
                    Archived = ::rkyv::tuple::$archived<
                        $(::rkyv::Archived<$element>),+
                    >,
                >,
            {
                const ORDER_CHECK: () = {
                    $(assert_ordered::<$element>();)+
                };

                fn cmp_view(
                    left: &Self::View<'_>,
                    right: &Self::View<'_>,
                ) -> core::cmp::Ordering {
                    let mut left = Frame::new(left);
                    let mut right = Frame::new(right);

                    $(
                        let ordering = frame::cmp_next::<$element>(&mut left, &mut right);
                        if ordering != core::cmp::Ordering::Equal {
                            return ordering;
                        }
                    )+

                    core::cmp::Ordering::Equal
                }

                fn cmp_archived(
                    left: &::rkyv::Archived<Self>,
                    right: &::rkyv::Archived<Self>,
                ) -> core::cmp::Ordering {
                    $(
                        let ordering = <$element as Orderable>::cmp_archived(
                            &left.$field,
                            &right.$field,
                        );
                        if ordering != core::cmp::Ordering::Equal {
                            return ordering;
                        }
                    )+

                    core::cmp::Ordering::Equal
                }
            }
        )+
    };
}

native_tuple!(
    (ArchivedTuple1; A: 0),
    (ArchivedTuple2; A: 0, B: 1),
    (ArchivedTuple3; A: 0, B: 1, C: 2),
    (ArchivedTuple4; A: 0, B: 1, C: 2, D: 3),
    (ArchivedTuple5; A: 0, B: 1, C: 2, D: 3, E: 4),
    (ArchivedTuple6; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5),
    (ArchivedTuple7; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6),
    (ArchivedTuple8; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7),
    (ArchivedTuple9; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8),
    (ArchivedTuple10; A: 0, B: 1, C: 2, D: 3, E: 4, F: 5, G: 6, H: 7, I: 8, J: 9),
    (
        ArchivedTuple11;
        A: 0,
        B: 1,
        C: 2,
        D: 3,
        E: 4,
        F: 5,
        G: 6,
        H: 7,
        I: 8,
        J: 9,
        K: 10
    ),
    (
        ArchivedTuple12;
        A: 0,
        B: 1,
        C: 2,
        D: 3,
        E: 4,
        F: 5,
        G: 6,
        H: 7,
        I: 8,
        J: 9,
        K: 10,
        L: 11
    ),
);
