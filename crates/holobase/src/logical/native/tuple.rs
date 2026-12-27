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

use super::*;

macro_rules! native_tuple {
    (@encode $value:ident; $a:ident:$first:tt, $b:ident:$second:tt) => {
        PairBytes::encode(&$value.$first, &$value.$second)
    };
    (@encode $value:ident; $($element:ident:$field:tt),+) => {{
        let mut output = Vec::with_capacity(Self::FIXED_WIDTH.unwrap_or(64));
        $(frame::push::<$element>($value.$field.as_input(), &mut output)?;)+
        Ok(output)
    }};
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
                const HAS_ZERO_WIDTH_SEQUENCE: bool = false $(|| $element::HAS_ZERO_WIDTH_SEQUENCE)+;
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
                type FieldView<'a> = ($($element::FieldView<'a>,)+);

                fn as_input(&self) -> &Self::Input {
                    self
                }

                fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
                    Ok(Self::input_bytes(value)?.into())
                }

                fn input_bytes(
                    value: &Self::Input,
                ) -> Result<impl AsRef<[u8]> + Into<Self::Bytes<'_>> + '_, CodecErr> {
                    const {
                        assert_storable::<Self>();
                    }
                    native_tuple!(@encode value; $($element:$field),+)
                }

                fn view(bytes: &[u8]) -> Self::View<'_> {
                    let mut frame = Frame::new(bytes);
                    $(frame.take::<$element>();)+
                    frame.finish();

                    bytes
                }

                fn to_owned(view: Self::View<'_>) -> Self::Owned {
                    let mut frame = Frame::new(view);

                    ($($element::to_owned($element::view(frame.take::<$element>())),)+)
                }

                fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
                    ($($element::view_field(&field.$field),)+)
                }
            }

            impl<$($element: Orderable),+> Orderable for ($($element,)+)
            where
                Self: ::rkyv::Archive<
                    Archived = ::rkyv::tuple::$archived<
                        $(::rkyv::Archived<$element>),+
                    >,
                >,
            {
                fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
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

/// Keep short compound keys inline. Both length prefixes count toward the limit.
enum PairBytes {
    Inline([u8; 64], usize),
    Heap(Vec<u8>),
}

impl PairBytes {
    #[inline]
    fn encode<A: Storable, B: Storable>(first: &A, second: &B) -> Result<Self, CodecErr> {
        let first = A::input_bytes(first.as_input())?;
        let second = B::input_bytes(second.as_input())?;
        let (first, second) = (first.as_ref(), second.as_ref());
        let (mut left, mut right) = ([0; 5], [0; 5]);
        let parts = [
            frame::prefix::<A>(first.len(), &mut left)?,
            first,
            frame::prefix::<B>(second.len(), &mut right)?,
            second,
        ];

        let mut bytes = [0; _];
        let len = parts
            .iter()
            .try_fold(0usize, |len, part| len.checked_add(part.len()))
            .filter(|&len| len <= isize::MAX as usize)
            .ok_or(CodecErr)?;
        if len > bytes.len() {
            return Ok(Self::Heap(parts.concat()));
        }

        let mut at = 0;
        for part in parts {
            bytes[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
        Ok(Self::Inline(bytes, len))
    }
}

impl AsRef<[u8]> for PairBytes {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Inline(bytes, len) => &bytes[..*len],
            Self::Heap(bytes) => bytes,
        }
    }
}

impl From<PairBytes> for Vec<u8> {
    fn from(pair: PairBytes) -> Self {
        match pair {
            PairBytes::Heap(bytes) => bytes,
            inline => inline.as_ref().to_vec(),
        }
    }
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
