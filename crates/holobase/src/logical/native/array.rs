//! Holobase - Native array logical types
//! ========================================
//!
//! Implements storage and ordering for fixed-length arrays.
//!
//! An array knows its element count from its type, so nothing about the count
//! is stored and elements follow the ordinary frame rule. With a fixed-width
//! element the encoding is a bare concatenation and the array itself is
//! fixed-width, `T::FIXED_WIDTH * N`. That product is only correct because a
//! frame stores element *root* encodings: the archived form of an element can
//! be a different size, as `char` is, three bytes at the root and four
//! archived.
//!
//! A fixed-width array is the shape worth caring about here. `[u8; 32]` is what
//! a content hash or an identifier is, and reporting a width lets redb lay out
//! the column without per-entry offsets.

use super::*;

impl<T: Storable, const N: usize> RkyvAdmitted for [T; N]
where
    Self: ::rkyv::Archive<Archived = [::rkyv::Archived<T>; N]>,
{
    const STRUCTURE_CHECK: () = {
        assert_storable::<T>();
    };
}

impl<T, const N: usize> Sealed for [T; N] {}

impl<T: Storable, const N: usize> Storable for [T; N]
where
    Self: ::rkyv::Archive<Archived = [::rkyv::Archived<T>; N]>,
{
    const SCHEMA: &'static Schema = &Schema::Array {
        item: T::SCHEMA,
        length: N,
    };
    const FIXED_WIDTH: Option<usize> = match T::FIXED_WIDTH {
        Some(width) => Some(width * N),
        None => None,
    };
    type Input = Self;
    type Owned = [T::Owned; N];
    type View<'a> = &'a [u8];
    type Bytes<'a> = Vec<u8>;

    fn as_input(&self) -> &Self::Input {
        self
    }

    fn bytes(value: &Self::Input) -> Result<Self::Bytes<'_>, CodecErr> {
        const {
            assert_storable::<Self>();
        }

        let mut output = Vec::with_capacity(T::FIXED_WIDTH.unwrap_or(2) * N);
        for element in value {
            frame::push::<T>(element.as_input(), &mut output)?;
        }

        Ok(output)
    }

    fn view(bytes: &[u8]) -> Result<Self::View<'_>, CodecErr> {
        let mut frame = Frame::new(bytes);
        for _ in 0..N {
            frame.take::<T>()?;
        }
        frame.finish()?;

        Ok(bytes)
    }

    fn to_owned(view: Self::View<'_>) -> Result<Self::Owned, CodecErr> {
        let mut frame = Frame::new(view);
        let mut owned = Vec::with_capacity(N);

        for _ in 0..N {
            owned.push(T::to_owned(T::view(frame.take::<T>()?)?)?);
        }

        owned.try_into().map_err(|_| {
            CodecErr::new(
                CodecPhase::ToOwned,
                format!("array frame did not yield {N} elements"),
            )
        })
    }
}

impl<T: Orderable, const N: usize> Orderable for [T; N]
where
    Self: ::rkyv::Archive<Archived = [::rkyv::Archived<T>; N]>,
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

        for _ in 0..N {
            let ordering = frame::cmp_next::<T>(&mut left, &mut right);
            if ordering != core::cmp::Ordering::Equal {
                return ordering;
            }
        }

        core::cmp::Ordering::Equal
    }

    fn cmp_archived(
        left: &::rkyv::Archived<Self>,
        right: &::rkyv::Archived<Self>,
    ) -> core::cmp::Ordering {
        for (left, right) in left.iter().zip(right) {
            let ordering = T::cmp_archived(left, right);
            if ordering != core::cmp::Ordering::Equal {
                return ordering;
            }
        }

        core::cmp::Ordering::Equal
    }
}

const _: () = assert_storable::<[u8; 1]>();
