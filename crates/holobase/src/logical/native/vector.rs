//! Holobase - Native vector logical types
//! ========================================
//!
//! Implements storage and ordering for variable-length sequences.
//!
//! A vector's length lives in the layout rather than in a stored count: with
//! fixed-width elements the count is the byte length divided by the width, and
//! with variable-width elements it is however many prefixed elements the frame
//! holds. So a `Vec<u8>` encodes to exactly its bytes, with no header of any
//! kind, and a `Vec<u32>` to its elements concatenated. The one type this
//! refuses is a sequence of zero-width elements, where no byte length can
//! recover a count; see [`frame`](super::frame).
//!
//! `Input` is `[T]` rather than `Vec<T>`, so a caller can look up or insert
//! from a slice without owning a vector first.
//!
//! Ordering is lexicographic and stops at the first element that decides it,
//! with a shorter sequence ordering before a longer one that begins with it.
//! Only the elements actually reached are decoded.

use super::*;

impl<T: Storable> RkyvAdmitted for Vec<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::vec::ArchivedVec<::rkyv::Archived<T>>>,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
        // In a record, such a list could be longer than the 32 bits of rkyv's length.
        assert!(
            size_of::<::rkyv::Archived<T>>() != 0,
            "a list cannot hold values that take no space"
        );
    };
}

impl<T> Sealed for Vec<T> {}

impl<T: Storable> Storable for Vec<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::vec::ArchivedVec<::rkyv::Archived<T>>>,
{
    const SCHEMA: &'static Schema = &Schema::Sequence(T::SCHEMA);
    type Input = [T];
    type Owned = Vec<T::Owned>;
    type View<'a> = &'a [u8];
    type Bytes<'a> = Vec<u8>;
    type FieldView<'a> = &'a ::rkyv::Archived<Self>;

    fn as_input(&self) -> &Self::Input {
        self.as_slice()
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        const {
            assert_storable::<Self>();
            frame::assert_nonzero_width::<T>();
        }

        let mut output = match T::FIXED_WIDTH {
            Some(width) => Vec::with_capacity(value.len() * width),
            None => Vec::with_capacity(value.len() * 2),
        };

        for element in value {
            frame::push::<T>(element.as_input(), &mut output)?;
        }

        Ok(output)
    }

    fn view(bytes: &[u8]) -> Self::View<'_> {
        frame::sequence_len::<T>(bytes);

        bytes
    }

    fn to_owned(view: Self::View<'_>) -> Self::Owned {
        let mut owned = Vec::with_capacity(frame::sequence_len::<T>(view));
        let mut frame = Frame::new(view);

        while !frame.is_empty() {
            owned.push(T::to_owned(T::view(frame.take::<T>())));
        }

        owned
    }

    fn view_field(field: &::rkyv::Archived<Self>) -> Self::FieldView<'_> {
        field
    }
}

impl<T: Orderable> Orderable for Vec<T>
where
    Self: ::rkyv::Archive<Archived = ::rkyv::vec::ArchivedVec<::rkyv::Archived<T>>>,
{
    fn cmp_key(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
        Self::cmp_view(&left, &right)
    }

    fn cmp_view(left: &Self::View<'_>, right: &Self::View<'_>) -> core::cmp::Ordering {
        if frame::holds_bytes::<T>() {
            return left.cmp(right);
        }

        let mut left = Frame::new(left);
        let mut right = Frame::new(right);

        loop {
            match (left.is_empty(), right.is_empty()) {
                (true, true) => return core::cmp::Ordering::Equal,
                (true, false) => return core::cmp::Ordering::Less,
                (false, true) => return core::cmp::Ordering::Greater,
                (false, false) => {
                    let ordering = frame::cmp_next::<T>(&mut left, &mut right);
                    if ordering != core::cmp::Ordering::Equal {
                        return ordering;
                    }
                }
            }
        }
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        let mut left = left.iter();
        let mut right = right.iter();

        loop {
            match (left.next(), right.next()) {
                (Some(left), Some(right)) => {
                    let ordering = T::cmp_archived(left, right);
                    if ordering != core::cmp::Ordering::Equal {
                        return ordering;
                    }
                }
                (Some(_), None) => return core::cmp::Ordering::Greater,
                (None, Some(_)) => return core::cmp::Ordering::Less,
                (None, None) => return core::cmp::Ordering::Equal,
            }
        }
    }
}

const _: () = assert_storable::<Vec<u8>>();
